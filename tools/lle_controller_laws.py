#!/usr/bin/env python3
"""Controller laws of the native engine against the LLE oracle: MIDI volume, swell, expression,
pedals and pitch bend, which the full-sound census never sends.

Each case sends one controller around the census note and is compared with the same program
without it, on each side by itself, so the unknown level scale of the oracle cancels. The native
side is rendered with the default options and with the opt-in firmware laws (`FIRMWARE_FLAGS`).

    cargo build --release -p nord-tools --bin lle_census_native --bin lle_engine_run
    uv run python tools/lle_controller_laws.py --work W --lle-dir DIR --backup BK.ns4b \
        --programs list.txt --out docs/research/data/native-vs-lle-controllers.csv

`list.txt` holds backup entry names (`Program/Bank A/X.ns4p`). `W` holds vendor-derived audio:
keep it out of the repository (D20, D128). The CSV holds numbers only.
"""

from __future__ import annotations

import argparse
import csv
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lle_census_audio as au
import lle_full_census as fc
import numpy as np

FIRMWARE_FLAGS = [
    "--firmware-volume-law",
    "--firmware-swell-law",
    "--firmware-bend-law",
    "--firmware-pedal-cc64",
    "--firmware-piano-soft-pedal",
]
#: Controller before the note, and after it (ticks).
BEFORE, PEDAL, BEND = 1200, 3000, 5000
SHORT_OFF = 5000
FIELDS = ["program", "engines", "case", "metric", "oracle", "native", "native_fw"]
#: Cents searched on either side of no shift.
BEND_RANGE = 1300


def script(off: int = fc.NOTE_OFF, extra: tuple[str, ...] = ()) -> list[str]:
    return [f"{fc.NOTE_ON}:on:{fc.NOTE}:{fc.VELOCITY}", f"{off}:off:{fc.NOTE}", *extra]


def cases() -> dict[str, tuple[str, str, list[str]]]:
    """Name to (metric, baseline name, events)."""
    out = {"long": ("", "", script()), "short": ("", "", script(SHORT_OFF))}
    for name, cc in (("volume", 7), ("swell", 4), ("expression", 11)):
        for value in (100, 64, 32):
            event = (f"{BEFORE}:cc:{cc}:{value}",)
            out[f"{name}{value}"] = ("level_db", "long", script(extra=event))
    out["soft"] = ("level_db", "long", script(extra=(f"{BEFORE}:cc:67:127",)))
    for name, cc, value in (("sustain", 64, 127), ("halfpedal", 64, 64), ("sostenuto", 66, 127)):
        out[name] = ("tail_db", "short", script(SHORT_OFF, (f"{PEDAL}:cc:{cc}:{value}",)))
    for name, value in (("bend_up", 16383), ("bend_down", 0)):
        out[name] = ("cents", "long", script(extra=(f"{BEND}:bend:{value}",)))
    return out


def log_spectrum(x: np.ndarray) -> np.ndarray:
    """Magnitude of the mono sum on a 1 cent grid from 100 Hz to 6 kHz."""
    mono = x.sum(axis=1)
    n = 1 << 18
    mag = np.abs(np.fft.rfft(mono * np.hanning(len(mono)), n))
    f = np.fft.rfftfreq(n, 1.0 / au.RATE)
    cents = np.arange(0.0, 1200.0 * np.log2(6000.0 / 100.0), 1.0)
    return np.interp(100.0 * 2.0 ** (cents / 1200.0), f, mag)


def pitch_shift_cents(x: np.ndarray, base: np.ndarray) -> float:
    """Shift of `x` against `base` that best lines up their log-frequency spectra."""
    a, b = log_spectrum(x), log_spectrum(base)
    lags = np.arange(-BEND_RANGE, BEND_RANGE + 1)
    score = [
        np.dot(a[max(k, 0) : len(a) + min(k, 0)], b[max(-k, 0) : len(b) - max(k, 0)]) for k in lags
    ]
    return float(lags[int(np.argmax(score))])


def tail_under_held(x: np.ndarray, off: int) -> float:
    """RMS from 40 ms after the note off to the end, dB under the held level."""
    held = x[au.HELD[0] : au.frame_of_tick(off)]
    tail = x[au.frame_of_tick(off) + round(0.040 * au.RATE) :]
    level = au.db(float(np.mean(held**2)))
    return max(au.db(float(np.mean(tail**2))) - level, au.TAIL_FLOOR_DB)


def value_of(metric: str, x: np.ndarray, base: np.ndarray) -> float | None:
    """The change the controller made, or `None` when a side is silent."""
    if au.db(float(np.mean(base[au.HELD[0] : au.HELD[1]] ** 2))) <= au.SILENT_DB:
        return None
    if metric == "cents":
        window = slice(au.frame_of_tick(BEND) + round(0.030 * au.RATE), au.HELD[1])
        return pitch_shift_cents(x[window], base[window])
    if metric == "tail_db":
        return tail_under_held(x, SHORT_OFF) - tail_under_held(base, SHORT_OFF)
    held = slice(au.HELD[0], au.HELD[1])
    power = float(np.mean(x[held] ** 2))
    base_power = float(np.mean(base[held] ** 2))
    return max(au.db(power) - au.db(base_power), au.TAIL_FLOOR_DB)


def native_renders(ns: argparse.Namespace) -> None:
    exe = ns.bin / "lle_census_native"
    for name, (_, _, events) in cases().items():
        for tag, flags in (("", []), ("-fw", FIRMWARE_FLAGS)):
            work = ns.work / "native-cases" / f"{name}{tag}"
            if (work / "index.jsonl").exists():
                continue
            cmd = fc.native_command(exe, ns.backup, work, ns.jobs, ns.programs, events)
            subprocess.run([*cmd, "--no-dry", *flags], check=True, stdout=subprocess.DEVNULL)


def oracle_extra(row: dict) -> tuple[str, ...]:
    """Oracle options of one program beyond the census ones. A sample program needs the voice
    cores' own pitch entry (`--sy-pitch-link`): the fixed entry of the census does not bend."""
    return ("--sy-pitch-link",) if "sample" in row["engines"] else ()


def oracle_renders(ns: argparse.Namespace, rows: list[dict]) -> None:
    exe = (ns.bin / "lle_engine_run").resolve()
    jobs = [
        (row, name, events)
        for row in rows
        for name, (_, _, events) in cases().items()
        if not fc.done(ns.work, row["slug"], f"wet-{name}")
    ]
    print(f"{len(jobs)} oracle runs pending", flush=True)

    def run(job: tuple[dict, str, list[str]]) -> None:
        row, name, events = job
        result = fc.run_oracle(
            ns.work, ns.lle_dir, exe, row, "wet", f"-{name}", events, oracle_extra(row)
        )
        print(row["slug"], name, result, flush=True)

    with ThreadPoolExecutor(ns.jobs) as pool:
        list(pool.map(run, jobs))


def missing_programs(listed: str, rows: list[dict]) -> list[str]:
    """Listed backup entries the native side did not render (a misspelt name renders nothing)."""
    have = {row["entry"] for row in rows}
    return [name for name in listed.splitlines() if name and name not in have]


def measure(work: Path, row: dict) -> list[dict]:
    """One CSV row per case of `row`."""

    def native(name: str) -> np.ndarray:
        wav = f"{row['slug']}.{fc.native_variant(row, 'wet')}.wav"
        return au.read_wav(work / "native-cases" / name / "native" / wav)

    def oracle(name: str) -> np.ndarray | None:
        variant = f"wet-{name}"
        if not fc.done(work, row["slug"], variant):
            return None
        return au.read_wav(fc.paths(work, row["slug"], variant)[0])

    out = []
    for name, (metric, base, _) in cases().items():
        if not metric:
            continue
        x, x0 = oracle(name), oracle(base)
        values = {
            "oracle": None if x is None or x0 is None else value_of(metric, x, x0),
            "native": value_of(metric, native(name), native(base)),
            "native_fw": value_of(metric, native(f"{name}-fw"), native(f"{base}-fw")),
        }
        line = {"program": row["slug"], "engines": "+".join(row["engines"])}
        line.update(case=name, metric=metric)
        line.update({k: "" if v is None else f"{v:.1f}" for k, v in values.items()})
        out.append(line)
    return out


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--lle-dir", type=Path, required=True)
    ap.add_argument("--backup", type=Path, required=True)
    ap.add_argument("--programs", type=Path, required=True, help="backup entry names, one per line")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--bin", type=Path, default=Path("target/release"))
    ap.add_argument("--jobs", type=int, default=4)
    return ap


def main(argv: list[str] | None = None) -> int:
    ns = parser().parse_args(argv)
    ns.work = ns.work.resolve()
    native_renders(ns)
    rows = [r for r in fc.load_index(ns.work / "native-cases" / "long") if "error" not in r]
    if missing := missing_programs(ns.programs.read_text(), rows):
        print(f"not in the backup: {', '.join(missing)}", file=sys.stderr)
        return 1
    oracle_renders(ns, rows)
    lines = [line for row in rows for line in measure(ns.work, row)]
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    with ns.out.open("w", newline="") as f:
        w = csv.DictWriter(f, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(lines)
    print(f"{len(lines)} rows written to {ns.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
