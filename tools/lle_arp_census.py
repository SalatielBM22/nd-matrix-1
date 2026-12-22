#!/usr/bin/env python3
"""The arpeggiator programs the synth-tap census left silent, with and without the Master Clock
feed: levels, ARM arp path call counts and arp step time (`docs/research/lle-arp-census.md`).

Inputs are two work directories of `lle_program_census.py run --tap-only` over those programs, one
plain and one with `NS4_LLE_MASTER_CLOCK=1`, and the golden image directory. For each program it
runs `lle_engine_run` five times (never committed) and `arp_trace` once, then writes one CSV row.

    python tools/lle_arp_census.py --work-off target/arp/off --work-on target/arp/on \
        --images .reference/lle166 --bin target/ci/release --scratch target/arp/run \
        --out docs/research/data/lle-arp-census.csv

Step time is the smallest gap between distinct note-on times of the arpeggiated layers, measured
the same way on both sides.
LLE note-ons are the pno2 key words of `--dump-msgs` (window `KEY_WORDS`, on when the bits
`KEY_ON_BITS` are both set). Provenance: EMPIRICAL (read off these runs, one run each; the word
format is not traced in firmware). Derived numbers only (D20, D128).
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from lle_program_census import SHARED, slug
from lle_synth_tap_census import program_row

#: EMPIRICAL: DM window of the per-voice key words on PNO core 2 (`--dump-msgs`, pno2).
KEY_WORDS = range(0xC1D00, 0xC1E00)
#: EMPIRICAL: set in a note-on word, clear in the matching note-off word.
KEY_ON_BITS = 0x0300_0000
#: Note-ons closer than this are one step (layers of one step post a few passes apart).
SAME_STEP_MS = 5.0
#: EMPIRICAL: messages before this pass belong to the boot recall, not to the key (tick 1500).
FIRST_PASS = 1300
#: ARM arp path (OS v1.66, `docs/research/lle-synth-voice-path.md`): Master Clock position
#: updater, pattern player, pattern listener, synth key handler.
ARM_FUNCS = {
    "updater": 0xC023DE74,
    "player": 0xC023B3EC,
    "listener": 0xC0123A18,
    "key_handler": 0xC01EC690,
}
#: Key-on time (tick 1500). A layer without an arpeggiator sounds there, off the arp grid.
KEY_ON_MS = 1500 / 24000 * 1000
KEY_ON_SLACK_MS = 1.0
COUNT_TICKS = 12000
STEP_TICKS = 30000
TICK_HZ = 24000
KEY = ["--note-on", "1500:60:100"]
NOTE_OFF = ["--note-off", "7500:60"]
#: `(column prefix, extra flags)` of the three call-count runs.
COUNT_RUNS = (
    ("off", KEY + NOTE_OFF),
    ("on", ["--master-clock"] + KEY + NOTE_OFF),
    ("nokey", ["--master-clock"]),
)
FIELDS = (
    "entry", "name", "tempo_bpm", "status_off", "status_on", "lle_lane_peak_dbfs",
    "lle_lane_rms_dbfs", "lle_host_peak_dbfs", "lle_host_rms_dbfs", "native_peak_dbfs",
    "native_rms_dbfs",
    *(f"{run}_{fn}_calls" for run, _ in COUNT_RUNS for fn in ARM_FUNCS),
    "native_step_ms", "lle_step_ms_boot_log", "lle_step_ms_boot_ports",
)  # fmt: skip


def arp_silent(path: Path) -> list[dict]:
    """The arpeggiator rows the synth-tap census reports silent."""
    with path.open(encoding="utf-8") as fh:
        return [
            {**r, "probe_peak": r["engine_run_peak"]}
            for r in csv.DictReader(fh)
            if r["arp"] == "1" and r["status"] == "silent"
        ]


def call_counts(report: str) -> dict[str, int]:
    """`arm-count 0x...: N calls` lines of a `lle_engine_run` report, by function name."""
    found = {
        int(a, 16): int(n) for a, n in re.findall(r"arm-count (0x[0-9a-f]+): (\d+) calls", report)
    }
    return {name: found[addr] for name, addr in ARM_FUNCS.items()}


def pass_ms(report: str) -> float:
    """Milliseconds of one DSP pass, from the `ran N ticks` and `passes M` lines."""
    ticks = int(re.search(r"ran (\d+) ticks", report).group(1))
    passes = int(re.search(r"^passes (\d+)", report, re.M).group(1))
    return ticks / passes / TICK_HZ * 1000.0


def note_on_ms(msgs: str, ms_per_pass: float) -> list[float]:
    """Times of the note-on key words in a `pno2.msgs` dump (`--msg PASS:WORD=VALUE`)."""
    times = []
    for p, w, v in re.findall(r"--msg (\d+):0x([0-9a-f]+)=0x([0-9a-f]+)", msgs):
        on = int(v, 16) & KEY_ON_BITS == KEY_ON_BITS
        if int(p) > FIRST_PASS and int(w, 16) in KEY_WORDS and on:
            times.append(int(p) * ms_per_pass)
    return times


def step_ms(times: list[float]) -> float | None:
    """Smallest gap between distinct onsets (a cluster counts at its latest member); `None` with
    fewer than two."""
    distinct: list[float] = []
    for t in sorted(times):
        if not distinct or t - distinct[-1] > SAME_STEP_MS:
            distinct.append(t)
        else:
            distinct[-1] = t
    gaps = [b - a for a, b in zip(distinct, distinct[1:])]
    return min(gaps) if gaps else None


def arp_onsets(times: list[float], unarped_layer: bool) -> list[float]:
    """The LLE onsets without the key-on ones when a layer without an arpeggiator sounds too."""
    if not unarped_layer:
        return times
    return [t for t in times if abs(t - KEY_ON_MS) > KEY_ON_SLACK_MS]


def has_unarped_layer(doc: dict) -> bool:
    return any(x["arp_mode"] == "Off" and x["events"] for x in doc["layers"])


def native_arp(doc: dict) -> tuple[float | None, float | None]:
    """`(tempo BPM, step ms)` of an `arp_trace` document, over the layers with an arpeggiator."""
    layers = [x for x in doc["layers"] if x["arp_mode"] != "Off"]
    times = [e["ms"] for x in layers for e in x["events"] if e["on"]]
    return (layers[0]["master_bpm"] if layers else None), step_ms(times)


def image_dir(out: Path, images: Path, eeprom: Path) -> Path:
    """An image directory that boots `eeprom`: chips by symlink, ARM files copied."""
    (out / "arm").mkdir(parents=True, exist_ok=True)
    for s in SHARED:
        if not (out / s).exists():
            (out / s).symlink_to((images / s).resolve())
    for name in ("bank0_CODE.bin", "bank0_SRAM.bin"):
        shutil.copy(images / "arm" / name, out / "arm" / name)
    shutil.copy(eeprom, out / "arm" / "eeprom.bin")
    shutil.copy(images / "boot_log.jsonl", out / "boot_log.jsonl")
    return out


def engine_run(bin_dir: Path, world: Path, ticks: int, flags: list[str]) -> str:
    cmd = [str(bin_dir / "lle_engine_run"), "--dir", str(world), "--ticks", str(ticks)]
    cmd += ["--runs", "1", "--volume", "127", "--synth-tap", *flags]
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def measure_program(args: argparse.Namespace, cause: dict) -> dict:
    sid = slug(cause["entry"])
    world = image_dir(
        args.scratch / sid, args.images, args.work_on / sid / "arm" / "eeprom-organ.bin"
    )
    boot = ["--boot-log", str(world / "boot_log.jsonl")]
    off, on = (program_row(w, cause) for w in (args.work_off, args.work_on))
    row = {k: on[k] for k in FIELDS if k in on}
    row |= {"status_off": off["status"], "status_on": on["status"]}
    for run, flags in COUNT_RUNS:
        arm = [x for a in ARM_FUNCS.values() for x in ("--arm-count", f"{a:#x}")]
        report = engine_run(args.bin, world, COUNT_TICKS, boot + flags + arm)
        row |= {f"{run}_{fn}_calls": n for fn, n in call_counts(report).items()}
    native = subprocess.run(
        [str(args.bin / "arp_trace"), str(args.work_on / "progs" / f"{sid}.ns4p")]
        + ["--keys", "60", "--seconds", "4"],
        check=True,
        capture_output=True,
        text=True,
    )
    doc = json.loads(native.stdout)
    row["tempo_bpm"], row["native_step_ms"] = native_arp(doc)
    for column, recall in (("boot_log", boot), ("boot_ports", ["--keep-boot-ports"])):
        msgs = world / f"msgs_{column}"
        flags = recall + ["--master-clock", "--dump-msgs", str(msgs)] + KEY
        report = engine_run(args.bin, world, STEP_TICKS, flags)
        text = (msgs / "pno2.msgs").read_text()
        onsets = arp_onsets(note_on_ms(text, pass_ms(report)), has_unarped_layer(doc))
        row[f"lle_step_ms_{column}"] = step_ms(onsets)
    return row


def round_row(r: dict) -> dict:
    return {
        k: (round(v, 1) if isinstance(v, float) else ("" if v is None else v)) for k, v in r.items()
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    for name in ("--work-off", "--work-on", "--images", "--bin", "--scratch", "--out"):
        ap.add_argument(name, type=Path, required=True)
    ap.add_argument(
        "--census", type=Path, default=Path("docs/research/data/lle-synth-tap-census.csv")
    )
    ap.add_argument("--jobs", type=int, default=4)
    ns = ap.parse_args(argv)
    with ThreadPoolExecutor(ns.jobs) as ex:
        rows = list(ex.map(lambda c: measure_program(ns, c), arp_silent(ns.census)))
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    with ns.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(round_row(r) for r in sorted(rows, key=lambda r: r["name"]))
    print(f"{ns.out}: {len(rows)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
