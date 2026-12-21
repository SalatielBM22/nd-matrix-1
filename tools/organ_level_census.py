"""Per-engine organ level census: native core against the LLE `pno1` lane and host (OQ24, D113).

One note (60, velocity 100) of every `pno1` organ program of
`docs/research/data/chain-tap-census.csv` is rendered by `ns4 render-patch` (three variants) and by
`lle_golden --scenario pno-key`
(`NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_FIR_ACCEL=1`, `NS4_LLE_CORE_ALIAS=pno1:pno2`,
`NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`). Every level follows the convention of
`tools/compare_core_lle.py`: mono mix, RMS over 0.0875 to 0.2375 s after the first sound, LLE host
words also in DAC terms (`x` + 6.02 dB). The result is grouped by organ engine: it answers whether
one `K` (`OutputLevel::ModelDefault`, D113) is consistent with the firmware lane per engine.

    python tools/organ_level_census.py --ns4 NS4.exe --lle LLE_GOLDEN.exe --lle-dir DIR \
        --base-eeprom DIR/arm/eeprom.bin --programs-root factory_programs --work WORK \
        --json out.json

Provenance: EMPIRICAL (measurement script, no constant from the firmware). `DAC_OFFSET_DB` is the
VERIFIED `fix(clip(2 x))` word of `lle-amp-stage.md` addendum 9.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import shutil
import statistics
import subprocess
import sys
from pathlib import Path

import numpy as np
from compare_core_lle import onset_s
from wav_stats import read_wav

#: Held window after the first sound, seconds (`compare_core_lle.py` convention).
HELD_S = (0.0875, 0.2375)
#: Host word `x` to DAC word: `fix(clip(2 x))`, dB. VERIFIED (lle-amp-stage addendum 9).
DAC_OFFSET_DB = 6.0206
#: The boot swell word `520 * 100^2 * 2^-23` (pedal 100) as dB under the neutral swell 1.0: the
#: LLE lane carries it, the native `chain` law uses the neutral swell. 4.154 dB.
#: VERIFIED (`output_level::swell_word`, `lle-amp-stage.md` addendum 12: CC 4 = 127 gives +4.15).
SWELL_BOOT_DB = -20.0 * math.log10(520 * 100 * 100 / 8388608.0)
#: Lane (PNO core 1) to DAC word: master `0.1866` and `fix(clip(2 x))`, `0.3732` = -8.561 dB.
#: VERIFIED by a run, not a unit test: `lle_golden --scenario pno-key` on Vintage Vox J3 reads lane
#: -33.45 and host DAC -42.01 dBFS (-8.56 dB, `organ-level-firmware-oracle.md` s3).
LANE_TO_DAC_DB = 20.0 * math.log10(0.3732)
#: Shortest run whose held window sits after the boot swell ramp (measured, see
#: `organ-level-firmware-oracle.md` s3: the Vox lane is within 0.1 dB of its final level from here).
SWELL_SETTLED_TICKS = 12000
#: ARM ticks of the default LLE run (the note is down at ticks / 8, 24,000 ticks = 1 s).
LLE_TICKS = SWELL_SETTLED_TICKS
#: Silence floor, linear.
FLOOR = 1e-9
#: `--tone-source` that selects the engine's own wheel or tone bank; other engines keep the default.
TONE_SOURCE = {"B3": "b3wheels", "Vox": "vox", "Farfisa": "farfisa"}
#: Engines in the report order.
#: Delta columns (dB, native minus LLE) that `summarize` aggregates.
DELTA_COLUMNS = (
    "chain_minus_dac",
    "chain_nofx_minus_dac",
    "chain_nofx_swell_minus_dac",
    "def_minus_dac",
    "tone_minus_dac",
    "def_minus_chain",
    "proc_nofx_swell_minus_dac",
)
ENGINES = ("B3", "Vox", "Farfisa", "Pipe1", "Pipe2", "Bass")


def to_db(x: float) -> float:
    """Linear amplitude to dB, floored."""
    return 20.0 * math.log10(max(x, FLOOR))


def held_rms_db(wav: bytes, held: tuple[float, float] = HELD_S) -> float | None:
    """Held-window RMS (dBFS, mono mix) after the first sound; None when the file is silent."""
    data, rate = read_wav(wav)
    mono = data.mean(axis=1) if data.ndim == 2 else data
    t0 = onset_s(mono, int(rate))
    if t0 is None:
        return None
    a, b = int((t0 + held[0]) * rate), int((t0 + held[1]) * rate)
    seg = mono[a:b]
    if seg.size == 0:
        return None
    return to_db(float(np.sqrt(np.mean(seg**2))))


def engine_of(inspect_json: dict) -> str:
    """Organ engine name of a program (`ns4 inspect --json`): the first `model` under `organ`."""

    def walk(node: object) -> str | None:
        if isinstance(node, dict):
            if "model" in node and isinstance(node["model"], str) and "model_b" in node:
                return node["model"]
            for v in node.values():
                found = walk(v)
                if found:
                    return found
        elif isinstance(node, list):
            for v in node:
                found = walk(v)
                if found:
                    return found
        return None

    return walk(inspect_json) or "unknown"


def pno1_programs(census_csv: Path) -> list[str]:
    """Entries of the census whose selected chain tap is the PNO core 1 lane (organ)."""
    with census_csv.open(newline="", encoding="utf-8") as fh:
        return [r["entry"] for r in csv.DictReader(fh) if r["tap"] == "pno1"]


def summarize(rows: list[dict]) -> dict:
    """Mean and median of each delta column per engine over the rows that have it.

    A row holds `engine` and any of the `*_minus_*` columns below
    (dB, native minus LLE). Engines with no value for a column give `n = 0`.
    """
    out: dict[str, dict] = {}
    for eng in sorted({r["engine"] for r in rows}):
        group = [r for r in rows if r["engine"] == eng]
        cols = {}
        for col in DELTA_COLUMNS:
            vals = [r[col] for r in group if r.get(col) is not None]
            cols[col] = (
                {
                    "n": len(vals),
                    "mean": statistics.fmean(vals),
                    "median": statistics.median(vals),
                    "sd": statistics.pstdev(vals),
                }
                if vals
                else {"n": 0, "mean": None, "median": None, "sd": None}
            )
        out[eng] = {"programs": len(group), **cols}
    return out


def lle_env(plain: bool) -> dict[str, str]:
    """`NS4_LLE_*` variables of the LLE run: the Leslie-chain install, or none when `plain`.

    The install steps every PNO1 slot and pushes Vox and Pipe programs over the per-pass step limit
    (`organ-level-per-engine.md` s2); the plain run keeps the lane and the host (FX1 gain only).
    """
    if plain:
        return {}
    return {
        "NS4_LLE_FX_INSTALL": "1000,25",
        "NS4_LLE_FIR_ACCEL": "1",
        "NS4_LLE_CORE_ALIAS": "pno1:pno2",
        "NS4_LLE_STRIP_TX": "pno2:c0000:fx1:2",
    }


def _run(cmd: list[str], env: dict | None = None, check: bool = True) -> None:
    subprocess.run(cmd, check=check, capture_output=True, env=env)


def _native(
    ns4: Path, prog: Path, out: Path, extra: list[str], note: int = 60, velocity: int = 100
) -> float | None:
    cmd = [str(ns4), "render-patch", str(prog), "--note", str(note), "--velocity", str(velocity)]
    cmd += ["--frames", "24000", "--hold", "12000", *extra, "--wav", str(out)]
    _run(cmd)
    return held_rms_db(out.read_bytes())


def measure(entry: str, args: argparse.Namespace) -> dict:
    """Render one program natively (three variants) and through the LLE; return the row."""
    prog = args.programs_root / entry
    note, vel = getattr(args, "note", 60), getattr(args, "velocity", 100)
    tag = "" if (note, vel) == (60, 100) else f"_n{note}_v{vel}"
    work = args.work / (Path(entry).stem.replace(" ", "_") + tag)
    work.mkdir(parents=True, exist_ok=True)
    info = json.loads(
        subprocess.run(
            [str(args.ns4), "inspect", str(prog), "--json"], check=True, capture_output=True
        ).stdout
    )
    eng = engine_of(info)
    row: dict = {"entry": entry, "engine": eng, "note": note, "velocity": vel}
    tone = TONE_SOURCE.get(eng)
    tone_args = ["--tone-source", tone] if tone else []
    kw = {"note": note, "velocity": vel}
    row["def"] = _native(args.ns4, prog, work / "def.wav", [], **kw)
    row["tone"] = _native(args.ns4, prog, work / "tone.wav", tone_args, **kw)
    row["chain"] = _native(
        args.ns4, prog, work / "chain.wav", [*tone_args, "--organ-level", "chain"], **kw
    )
    # The LLE lane is taken before the program's FX; a native render with the organ FX off is
    # the like-for-like operand (`--organ-fx off`, a one-byte-patch edit of the program).
    nofx = work / "nofx.ns4p"
    _run([str(args.ns4), "store-program", str(prog), str(nofx), "--organ-fx", "off"])
    row["tone_nofx"] = _native(args.ns4, nofx, work / "tone_nofx.wav", tone_args, **kw)
    row["chain_nofx"] = _native(
        args.ns4, nofx, work / "chain_nofx.wav", [*tone_args, "--organ-level", "chain"], **kw
    )
    if eng == "Farfisa" and getattr(args, "farfisa_processor", False):
        # opt-in firmware key stage (key weight 1/48 and the measured line gain), FX off
        row["proc_nofx"] = _native(
            args.ns4,
            nofx,
            work / "proc_nofx.wav",
            [*tone_args, "--organ-level", "chain", "--farfisa-processor", "on"],
            **kw,
        )
        if row["proc_nofx"] == row["chain_nofx"]:
            # no OS update file: the stage falls back to the default bus (D22), not a measurement
            row["proc_nofx"] = None
    outdir = work / "out"
    if not args.skip_lle:
        shutil.rmtree(outdir, ignore_errors=True)  # a failed run must not leave an old WAV to read
        lle_dir = args.lle_dir  # serial runs: only `arm/eeprom-organ.bin` changes per program
        _run(
            [
                sys.executable,
                str(Path(__file__).with_name("make_program_eeprom.py")),
                str(args.base_eeprom),
                str(prog),
                str(lle_dir / "arm" / "eeprom-organ.bin"),
            ]
        )
        env = dict(os.environ, **lle_env(args.plain_lle))
        key = [] if (note, vel) == (60, 100) else ["--notes", str(note), "--velocity", str(vel)]
        # exits 1 without a golden pin; the WAVs are the result
        _run(
            [
                str(args.lle),
                "--dir",
                str(lle_dir),
                "--scenario",
                "pno-key",
                "--ticks",
                str(args.ticks),
                "--wav",
                str(outdir),
                *key,
            ],
            env,
            check=False,
        )
    lane = next(outdir.glob("*_pno1.wav"), None)
    host = next(outdir.glob("*_fx1.wav"), None)
    row["lane"] = held_rms_db(lane.read_bytes()) if lane else None
    host_x = held_rms_db(host.read_bytes()) if host else None
    row["host_dac"] = None if host_x is None else host_x + DAC_OFFSET_DB
    if row["host_dac"] is None and row["lane"] is not None:
        # a plain run has no routed host (FX1 stays silent): the lane through the verified gain
        row["host_dac"] = row["lane"] + LANE_TO_DAC_DB
        row["host_from_lane"] = True
    return add_deltas(row)


def add_deltas(row: dict) -> dict:
    """Fill the native-minus-LLE deltas that both operands exist for (dB)."""

    def diff(a: float | None, b: float | None) -> float | None:
        return None if a is None or b is None else a - b

    # `chain` includes the FX output path 0.3732 (-8.56 dB), exactly the lane-to-DAC step of the
    # LLE (master 0.1866, then `fix(clip(2 x))`), so it is compared with the host in DAC terms.
    row["chain_minus_dac"] = diff(row.get("chain"), row.get("host_dac"))
    row["chain_nofx_minus_dac"] = diff(row.get("chain_nofx"), row.get("host_dac"))
    nofx = row["chain_nofx_minus_dac"]
    row["chain_nofx_swell_minus_dac"] = None if nofx is None else nofx - SWELL_BOOT_DB
    proc = diff(row.get("proc_nofx"), row.get("host_dac"))
    row["proc_nofx_swell_minus_dac"] = None if proc is None else proc - SWELL_BOOT_DB
    row["def_minus_dac"] = diff(row.get("def"), row.get("host_dac"))
    row["tone_minus_dac"] = diff(row.get("tone"), row.get("host_dac"))
    row["def_minus_chain"] = diff(row.get("def"), row.get("chain"))
    return row


def _bounded(text: str, lo: int, hi: int, what: str) -> int:
    """An int in [lo, hi]; the native render clamps and the LLE rejects other values."""
    value = int(text)
    if not lo <= value <= hi:
        raise argparse.ArgumentTypeError(f"{what} must be {lo}..{hi}, got {value}")
    return value


def _midi_note(text: str) -> int:
    return _bounded(text, 0, 127, "note")


def _midi_velocity(text: str) -> int:
    return _bounded(text, 1, 127, "velocity")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--ns4", type=Path, required=True)
    ap.add_argument("--lle", type=Path, required=True)
    ap.add_argument("--lle-dir", type=Path, required=True)
    ap.add_argument("--base-eeprom", type=Path, required=True)
    ap.add_argument("--programs-root", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument(
        "--census",
        type=Path,
        default=Path(__file__).parent.parent / "docs/research/data/chain-tap-census.csv",
    )
    ap.add_argument("--skip-lle", action="store_true", help="reuse the LLE WAVs under --work")
    ap.add_argument(
        "--plain-lle", action="store_true", help="no NS4_LLE_* install variables (Vox, Pipe)"
    )
    ap.add_argument(
        "--entry", action="append", help="program entry to measure (repeatable; replaces --census)"
    )
    ap.add_argument(
        "--ticks",
        type=int,
        default=LLE_TICKS,
        help="ARM ticks of the LLE run; the key is down at ticks / 8 and the swell word needs "
        f">= {SWELL_SETTLED_TICKS} to settle",
    )
    ap.add_argument(
        "--farfisa-processor",
        action="store_true",
        help="also render Farfisa programs with the opt-in firmware key stage",
    )
    ap.add_argument("--note", type=_midi_note, default=60, help="MIDI note 0..127 of both operands")
    ap.add_argument(
        "--velocity", type=_midi_velocity, default=100, help="note-on velocity 1..127 of both"
    )
    ap.add_argument("--only", help="substring filter on the entry name")
    ap.add_argument("--json", type=Path)
    args = ap.parse_args(argv)
    rows = []
    for entry in args.entry or pno1_programs(args.census):
        if args.only and args.only not in entry:
            continue
        try:
            rows.append(measure(entry, args))
        except (subprocess.CalledProcessError, OSError, ValueError) as exc:
            rows.append({"entry": entry, "engine": "failed", "error": str(exc)[:200]})
        print(json.dumps(rows[-1]), flush=True)
    result = {"rows": rows, "by_engine": summarize([r for r in rows if r["engine"] != "failed"])}
    if args.json:
        args.json.write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(json.dumps(result["by_engine"], indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
