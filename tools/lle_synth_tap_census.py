#!/usr/bin/env python3
"""Per-program table of the synth-tap census: which silent programs now sound and how loud.

`lle_program_census.py run --tap-only` runs the programs `lle-silent-causes.csv` calls
`synth_tap` through `lle_golden` with `NS4_LLE_SYNTH_TAP=1` (the synth voice records of PNO core 2
added to its lane, a unity-gain stand-in). This tool reads that work directory and the cause
table and writes one row per program: status, peak and held-window RMS of the LLE lane (`pno2`)
and host, the same two numbers of the native render, the LLE-minus-native level, and for rows that
stay silent the reason. It prints the totals as JSON.

    python tools/lle_synth_tap_census.py --work target/census/W \
        --causes docs/research/data/lle-silent-causes.csv \
        --out docs/research/data/lle-synth-tap-census.csv

Provenance: EMPIRICAL (one deterministic run per program). **The tap has unity gain (ASSUMED,
`nord-sharc` `audio_bus_voice.rs`): `lle_minus_native_db` is NOT a parity number.** Only the
shape is meaningful: levels do not even rank programs (rank correlation 0.11 with the native
level) until the real synth gain path is modelled (OQ70, ns4-y6wg).
Derived numbers only; no firmware bytes, programs or audio (D20, D128).
"""

from __future__ import annotations

import argparse
import csv
import json
from collections import Counter
from pathlib import Path

import lle_parity_census as c
import numpy as np
import organ_level_census as olc
from lle_program_census import TAP_CHIP, slug
from wav_stats import read_wav

TICKS = 12000
#: Held-window RMS at or under this is the floor of `to_db`, not a level (dBFS).
SILENT_RMS_DB = -170.0
FIELDS = (
    "entry", "name", "layers", "arp", "status", "lle_lane_peak_dbfs", "lle_lane_rms_dbfs",
    "lle_host_peak_dbfs", "lle_host_rms_dbfs", "native_peak_dbfs", "native_rms_dbfs",
    "lane_minus_native_db", "host_minus_native_db", "engine_run_peak", "silent_why",
)  # fmt: skip
#: Silent in `lle_engine_run --synth-tap --master-clock` too (`lle-silent-programs.md` s3).
STILL_SILENT = ("Ghost Melody", "Memory Glitch")


def wav_levels(path: Path) -> tuple[float | None, float | None]:
    """`(peak dBFS, held-window RMS dBFS)` of a WAV, `None` when missing or silent."""
    if not path.exists():
        return None, None
    data, _ = read_wav(path.read_bytes())
    peak = float(np.abs(data).max()) if data.size else 0.0
    if peak <= 0:
        return None, None
    rms = olc.held_rms_db(path.read_bytes())
    # a zero held window is floored to -180 dBFS by `to_db`: that is no measurement
    return olc.to_db(peak), None if rms is None or rms <= SILENT_RMS_DB else rms


def diff(a: float | None, b: float | None) -> float | None:
    return None if a is None or b is None else a - b


def silent_why(row: dict) -> str:
    """Reason a program stays silent with the tap (`lle_engine_run` probe columns of the causes)."""
    if row["name"] in STILL_SILENT:
        return "silent in lle_engine_run with tap and Master Clock too; first missing step unknown"
    if row["arp"] == "1":
        return "arpeggiator: needs the Master Clock feed (lle_engine_run --master-clock)"
    if row["engine_run_peak"] and float(row["engine_run_peak"]) > 0:
        return (
            "audible in lle_engine_run (--keep-boot-ports) but not in golden: boot recall differs"
        )
    return "unknown"


def golden_completed(log: Path) -> bool:
    """`lle_golden` prints `wrote PINS` as its last step: the log alone (created before the
    run) does not show that the render finished."""
    if not log.exists():
        return False
    return any(line.startswith("wrote ") for line in log.read_text(errors="replace").splitlines())


def program_row(work: Path, cause: dict) -> dict:
    sid = slug(cause["entry"])
    wav = work / sid / "wav_tap"
    lane_peak, lane_rms = wav_levels(wav / f"pno-key_{TICKS}_{TAP_CHIP}.wav")
    host_peak, host_rms = wav_levels(wav / f"pno-key_{TICKS}.wav")
    native = work / "native" / f"{c.stem(cause['entry'])}_def.wav"
    nat_peak, nat_rms = wav_levels(native)
    row = {
        "entry": cause["entry"],
        "name": cause["name"],
        "layers": cause["layers"],
        "arp": cause["arp"],
        "lle_lane_peak_dbfs": lane_peak,
        "lle_lane_rms_dbfs": lane_rms,
        "lle_host_peak_dbfs": host_peak,
        "lle_host_rms_dbfs": host_rms,
        "native_peak_dbfs": nat_peak,
        "native_rms_dbfs": nat_rms,
        "lane_minus_native_db": diff(lane_rms, nat_rms),
        "host_minus_native_db": diff(host_rms, nat_rms),
        "engine_run_peak": cause["probe_peak"],
    }
    sounds = lane_peak is not None or host_peak is not None
    if not golden_completed(work / sid / "log_tap.txt"):
        row["status"] = "not_run"
    elif not sounds:
        row["status"] = "silent"
    else:
        row["status"] = "compared" if row["lane_minus_native_db"] is not None else "audible_no_rms"
    row["silent_why"] = silent_why(row) if row["status"] == "silent" else ""
    return row


def summarize(rows: list[dict]) -> dict:
    """Totals, and the spread of the LLE-minus-native lane level over the compared rows."""
    status = Counter(r["status"] for r in rows)
    gaps = [r["lane_minus_native_db"] for r in rows if r["lane_minus_native_db"] is not None]
    out: dict = {"programs": len(rows), "status": dict(status)}
    out["silent_why"] = dict(Counter(r["silent_why"] for r in rows if r["silent_why"]))
    if gaps:
        out["lane_minus_native_db"] = {
            "median": round(float(np.median(gaps)), 1),
            "min": round(min(gaps), 1),
            "max": round(max(gaps), 1),
        }
    return out


def round_row(r: dict) -> dict:
    return {
        k: (round(v, 1) if isinstance(v, float) else ("" if v is None else v)) for k, v in r.items()
    }


def read_causes(path: Path, primary: str = "synth_tap") -> list[dict]:
    with path.open(encoding="utf-8") as fh:
        return [r for r in csv.DictReader(fh) if r["primary"] == primary]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--causes", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    rows = [program_row(ns.work, r) for r in read_causes(ns.causes)]
    rows.sort(key=lambda r: (r["status"] != "compared", r["name"]))
    ns.out.parent.mkdir(parents=True, exist_ok=True)
    with ns.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(round_row(r) for r in rows)
    print(json.dumps(summarize(rows), indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
