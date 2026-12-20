#!/usr/bin/env python3
"""LLE parity census: which lanes the LLE sounds for a held key, and how far the native core is.

For each lane of `LANES` (one factory program per engine) this drives `lle_golden` (the real
ARM + SHARC images, one scenario, WAVs of the host and every chip that sounded) and `ns4
render-patch` (the native core, same program, note 60 velocity 100), then compares the two with
`compare_core_lle.compare` and writes one JSON table (`docs/research/data/lle-parity-census.json`).

    python tools/lle_parity_census.py run --work C:/tmp/census --images C:/tmp/lledir6 \
        --backup "Nord Stage 4 Factory Restore RevK v1.66.ns4b" --bin C:/tmp/target-census/release
    python tools/lle_parity_census.py collect --work C:/tmp/census --out table.json

`run` writes `WORK/<lane>/` (images, the program stored in its EEPROM files, `wav_<tag>/`,
`log_<tag>.txt`) and `WORK/native/<program>_<def|all>.wav`; `--route` adds the opt-in stand-ins
of the organ lane notes (FX install pump, core alias, strip transmit; env of `ROUTE_ENV`) under
the tag `route`. `collect` reads that layout only, so it also reruns on a work dir made by hand.

Firmware images, programs and WAVs stay in the work dir (git-ignored scratch, D20, D128); the
table holds derived numbers only. Provenance: EMPIRICAL (measurement script); nothing here is a
firmware constant, except `TICKS_PER_S` (ASSUMED, the golden's convention, golden-audio.md s1).
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import struct
import subprocess
import sys
from pathlib import Path

import compare_core_lle as cc
import numpy as np
from lle_parity_lanes import LANE_CHIP, LANES, ROUTE_ENV
from wav_stats import read_wav

#: ARM ticks per second of virtual time in the golden harness (`golden-audio.md` s1: 24,000
#: ticks = 1 s). The note script is on at 1/8 and off at 5/8 of the run (`Scenario::events`).
TICKS_PER_S = 24000.0
#: Stage order for "last audible stage" (source first, host last).
CHAIN = ["pno1", "pno2", "org1", "org2", "smp", "sy", "fx1", "fx2", "host"]


def stem(entry: str) -> str:
    """File stem of a backup entry with spaces as underscores (`B3_Old_Forest`)."""
    return Path(entry).stem.replace(" ", "_")


def peak_from_hex(h: str) -> float:
    """The peak the golden prints as the hex bits of an f32."""
    return struct.unpack(">f", bytes.fromhex(h))[0]


def peak_db(peak: float) -> float | None:
    return None if peak <= 0 else 20 * math.log10(peak)


def note_times_s(ticks: int) -> tuple[float, float]:
    """(note on, note off) in seconds of the LLE file: 1/8 and 5/8 of the run."""
    return ticks / 8 / TICKS_PER_S, ticks * 5 / 8 / TICKS_PER_S


def parse_golden_log(text: str) -> dict[str, dict]:
    """`{chip: {state, peak, first}}` from the `driven` / `silent` lines of `lle_golden`."""
    rows: dict[str, dict] = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) < 8 or parts[2] not in ("driven", "silent") or "@" not in parts[0]:
            continue
        kv = dict(p.split("=", 1) for p in parts[3:] if "=" in p)
        first = kv.get("first", "-")
        rows[parts[1]] = {
            "state": parts[2],
            "peak": peak_from_hex(kv["peak"]),
            "first": None if first == "-" else int(first),
        }
    return rows


def lane_verdict(rows: dict[str, dict], native_peak_db: float | None) -> dict:
    """Is the host audible, which stage is the last that sounds, and can it be compared."""
    host = rows.get("host", {})
    audible = host.get("peak", 0.0) > 0
    sounding = [c for c in CHAIN if rows.get(c, {}).get("peak", 0.0) > 0]
    return {
        "host_audible": audible,
        "last_audible": sounding[-1] if sounding else None,
        "chips_audible": sounding,
        "host_peak_dbfs": peak_db(host.get("peak", 0.0)),
        "compare": audible and native_peak_db is not None,
    }


def compare_files(
    core: Path,
    lle: Path,
    lle_on: float,
    lle_off: float | None,
    core_off: float | None,
    f0: float | None,
) -> dict:
    """`compare_core_lle.compare` on two WAV files, reduced to the numbers the table keeps."""
    ca, cr = read_wav(core.read_bytes())
    la, lr = read_wav(lle.read_bytes())
    rep = cc.compare(
        cc.to_mono(ca),
        cc.to_mono(la),
        lle_rate=float(lr),
        core_rate=int(cr),
        lle_on=lle_on,
        core_off=core_off,
        lle_off=lle_off,
        f0=f0,
    )
    out: dict = {"core": rep["core"], "lle": rep["lle"]}
    if "error" in rep:
        out["error"] = rep["error"]
        return out
    out["level_diff_db"] = rep["level_diff_db"]
    out["shape_mean_abs_db"] = rep["shape"]["mean_abs_db"]
    out["shape_tilt_db_oct"] = rep["shape"].get("tilt_db_oct")
    out["bands_db_diff"] = {k: v["diff"] for k, v in rep["bands_db"].items()}
    if "held" in rep:
        out["held_rms_diff_db"] = rep["held"]["diff_rms_db"]
    if "envelope" in rep:
        out["envelope_corr"] = rep["envelope"]["corr"]
    return out


def native_hold_frames(ticks: int, rate: int = 48000) -> int:
    """Frames the native note is held: the LLE note length (1/8 to 5/8 of the run) at `rate`."""
    on, off = note_times_s(ticks)
    return round((off - on) * rate)


def native_render_command(
    ns4: Path, lane: dict, backup: str, out: Path, flags: list[str]
) -> list[str]:
    """`ns4 render-patch` for a lane with the note held as long as the LLE run held it."""
    return [
        str(ns4 / "ns4"),
        "render-patch",
        lane["entry"],
        "--backup",
        backup,
        "--note",
        "60",
        "--velocity",
        "100",
        "--frames",
        "24000",
        "--hold",
        str(native_hold_frames(lane["ticks"])),
        *flags,
        "--wav",
        str(out),
    ]


def golden_command(binary: str, world: Path, scenario: str, ticks: int, wav_dir: Path) -> list[str]:
    return [
        binary,
        "--dir",
        str(world),
        "--scenario",
        scenario,
        "--ticks",
        str(ticks),
        "--pins",
        str(world / f"pins_{wav_dir.name.removeprefix('wav_')}.txt"),
        "--write",
        "--wav",
        str(wav_dir),
    ]


def fx_null_summary(csv_text: str) -> dict[str, dict]:
    """Per FX family from `fx_parity_null` CSV: case count, [min, max] of the engine-chain null and
    of the default (`FirmwareFx::PARITY`) null against the firmware model, dB, and the worst case.
    The engine column is the chain with no ports (a bare engine), the parity column the default."""
    fam: dict[str, list[tuple[str, float, float]]] = {}
    for line in csv_text.splitlines()[1:]:
        p = line.split(",")
        if len(p) >= 5:
            fam.setdefault(p[0], []).append((p[1], float(p[3]), float(p[4])))
    out = {}
    for name, rows in fam.items():
        e, q = [r[1] for r in rows], [r[2] for r in rows]
        out[name] = {
            "cases": len(rows),
            "engine_db": [min(e), max(e)],
            "parity_db": [min(q), max(q)],
            "worst_parity_case": max(rows, key=lambda r: r[2])[0],
        }
    return out


def _r1(x: float | None) -> float | None:
    return None if x is None else round(x, 1)


def committed_row(r: dict) -> dict:
    """One `collect_lane` row in the format of `docs/research/data/lle-parity-census.json`.

    `native_minus_lle_*` is the native render minus the LLE capture (the negation of the
    `held_rms_diff_db` of `compare_core_lle`, which is LLE minus native), rounded to 0.1 dB.
    """

    def gap(side: str, variant: str) -> float | None:
        cmp = r[side].get(variant)
        if not cmp or "error" in cmp or "held_rms_diff_db" not in cmp:
            return None
        return _r1(-cmp["held_rms_diff_db"])

    lane_def = r["compare_lane"].get("def") or {}
    bands = lane_def.get("bands_db_diff")
    return {
        "lane": r["lane"],
        "engine": r["engine"],
        "program": r["program"],
        "scenario": r["scenario"],
        "ticks": r["ticks"],
        "config": r["tag"],
        "host_audible": r["host_audible"],
        "last_audible_stage": r["last_audible"],
        "chips_audible": r["chips_audible"],
        "lle_host_peak_dbfs": _r1(r["host_peak_dbfs"]),
        "native_peak_dbfs": _r1(r["native_peak_dbfs"]),
        "native_minus_lle_held_rms_db": {
            "host_default": gap("compare_host", "def"),
            "host_firmware_all": gap("compare_host", "all"),
            "lane_default": gap("compare_lane", "def"),
            "lane_firmware_all": gap("compare_lane", "all"),
        },
        "shape_mean_abs_db_lane_default": _r1(lane_def.get("shape_mean_abs_db")),
        "lle_minus_native_bands_db_lane_default": (
            None if not bands else {k: _r1(v) for k, v in bands.items()}
        ),
        "chips": {k: {**v, "peak_dbfs": _r1(v["peak_dbfs"])} for k, v in r["chips"].items()},
    }


TABLE_NOTE = (
    "Derived numbers only (D20, D128). native_minus_lle = native render minus LLE capture, "
    "held-window RMS (compare_core_lle convention). Lanes: tools/lle_parity_census.py collect. "
    "config plain = golden default; route = opt-in stand-ins (FX install pump, core alias, "
    "strip tx)."
)


def write_table(
    path: Path, lanes: list[dict], fx: dict | None = None, *, checked: str, base: str
) -> None:
    """Write the committed census JSON from raw `collect_lane` rows (`checked` is the run date)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    doc: dict = {
        "schema": 1,
        "checked": checked,
        "base": base,
        "note": TABLE_NOTE,
        "lanes": [committed_row(x) for x in lanes],
    }
    if fx is not None:
        doc["fx_null"] = fx
    path.write_text(json.dumps(doc, indent=1) + "\n")


def collect_lane(work: Path, lane: dict, tag: str) -> dict | None:
    log = work / lane["id"] / f"log_{tag}.txt"
    if not log.exists():
        return None
    rows = parse_golden_log(log.read_text())
    wav_dir = work / lane["id"] / f"wav_{tag}"
    sc, ticks = lane["scenario"], lane["ticks"]
    host_wav = wav_dir / f"{sc}_{ticks}.wav"
    chip = LANE_CHIP[sc]
    chip_wav = wav_dir / f"{sc}_{ticks}_{chip}.wav"
    native = {v: work / "native" / f"{stem(lane['entry'])}_{v}.wav" for v in ("def", "all")}
    on, off = note_times_s(ticks)
    native_peak = None
    if native["def"].exists():
        a, _ = read_wav(native["def"].read_bytes())
        native_peak = peak_db(float(np.abs(a).max()))
    row = {
        "lane": lane["id"],
        "engine": lane["engine"],
        "program": Path(lane["entry"]).stem,
        "scenario": sc,
        "ticks": ticks,
        "tag": tag,
        "native_peak_dbfs": native_peak,
        "chips": {
            k: {"state": v["state"], "peak_dbfs": peak_db(v["peak"]), "first_frame": v["first"]}
            for k, v in rows.items()
        },
    }
    row.update(lane_verdict(rows, native_peak))
    row["compare_host"], row["compare_lane"] = {}, {}
    for variant, path in native.items():
        if not path.exists():
            continue
        core_off = min(0.25, off - on)
        if host_wav.exists() and row["host_audible"]:
            row["compare_host"][variant] = compare_files(
                path, host_wav, on, off, core_off, lane["f0"]
            )
        if chip_wav.exists():
            row["compare_lane"][variant] = compare_files(
                path, chip_wav, on, off, core_off, lane["f0"]
            )
    return row


def run_lane(args: argparse.Namespace, lane: dict, tag: str) -> None:
    world = args.work / lane["id"]
    (world / "arm").mkdir(parents=True, exist_ok=True)
    for s in ("FX", "ORG", "PNO", "SMP", "SY"):
        if not (world / s).exists():
            shutil.copytree(args.images / s, world / s)
    shutil.copy(args.images / "boot_log.jsonl", world / "boot_log.jsonl")
    for f in ("bank0_CODE.bin", "bank0_SRAM.bin", "sample.nsmp4"):
        if (args.images / "arm" / f).exists():
            shutil.copy(args.images / "arm" / f, world / "arm" / f)
    if lane["scenario"] == "smp-key":
        shutil.copy(args.images / "arm" / "piano.npno", world / "arm" / "piano.npno")
    prog = args.work / "progs" / f"{stem(lane['entry'])}.ns4p"
    prog.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [args.bin / "ns4", "backup", args.backup, "--extract", lane["entry"], str(prog)], check=True
    )
    import make_program_eeprom as mpe

    image = mpe.make_image(
        (args.images / "arm" / "eeprom.bin").read_bytes(), prog.read_bytes(), prog.stem
    )
    for name in ("eeprom-organ.bin", "eeprom-sample.bin", "eeprom-piano.bin"):
        (world / "arm" / name).write_bytes(image)
    wav_dir = world / f"wav_{tag}"
    wav_dir.mkdir(exist_ok=True)
    env = dict(os.environ, **(ROUTE_ENV if tag == "route" else {}))
    cmd = golden_command(
        str(args.bin / "lle_golden"), world, lane["scenario"], lane["ticks"], wav_dir
    )
    with (world / f"log_{tag}.txt").open("w") as fh:
        subprocess.run(cmd, check=True, stdout=fh, stderr=subprocess.STDOUT, env=env)
    (args.work / "native").mkdir(exist_ok=True)
    for v, flags in (("def", []), ("all", ["--firmware-all", "--firmware-routing"])):
        out = args.work / "native" / f"{stem(lane['entry'])}_{v}.wav"
        subprocess.run(native_render_command(args.bin, lane, args.backup, out, flags), check=True)


def run_tags(lane: dict, route: bool) -> tuple[str, ...]:
    """Configs per lane: the route stand-ins alias PNO cores, so only organ lanes get them."""
    organ = str(lane["engine"]).startswith("organ")
    return ("plain", "route") if route and organ else ("plain",)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--work", type=Path, required=True)
    r.add_argument(
        "--images", type=Path, required=True, help="golden directory with FX ORG PNO SMP SY arm"
    )
    r.add_argument("--backup", required=True)
    r.add_argument("--bin", type=Path, required=True, help="release dir with ns4 and lle_golden")
    r.add_argument("--route", action="store_true", help="also run the opt-in stand-ins (tag route)")
    r.add_argument("--lane", action="append", help="lane id (default all)")
    c = sub.add_parser("collect")
    c.add_argument("--work", type=Path, required=True)
    c.add_argument("--out", type=Path, required=True)
    c.add_argument("--checked", required=True, help="run date written to the table (YYYY-MM-DD)")
    c.add_argument("--base", required=True, help="commit the run was built from, e.g. 'main @ abc'")
    c.add_argument("--fx-csv", type=Path, help="stdout of fx_parity_null, summarised per family")
    ns = ap.parse_args(argv)
    if ns.cmd == "run":
        for lane in LANES:
            if ns.lane and lane["id"] not in ns.lane:
                continue
            for tag in run_tags(lane, ns.route):
                run_lane(ns, lane, tag)
        return 0
    table = [
        x for lane in LANES for tag in ("plain", "route") if (x := collect_lane(ns.work, lane, tag))
    ]
    fx = fx_null_summary(ns.fx_csv.read_text()) if ns.fx_csv else None
    write_table(ns.out, table, fx, checked=ns.checked, base=ns.base)
    print(f"{ns.out}: {len(table)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
