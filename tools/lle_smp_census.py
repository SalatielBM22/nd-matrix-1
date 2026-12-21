#!/usr/bin/env python3
"""Opt-in `smp` census config: play piano and sample-A programs in the scenario their layers need.

`lle_program_census.py` plays every program on `pno-key`, which leaves 93 piano programs and 28
sample-A programs silent (`docs/research/lle-silent-programs.md` s2). This config picks the
scenario per program from its sounding layers (`lle_census_routing.scenario_for`) and, for piano,
binds the program's own `.npno` (resolved by the native renderer, `ns4 render-patch` `Sounds:`
line) as `arm/piano.npno` for `smp-key`. `lle_golden` runs `smp-key` with the SMP bus tap, a
stand-in (`SMP_BUS_TAP`, ASSUMED; `NS4_LLE_SMP_NO_BUS_TAP` turns it off), so lane levels are a
presence and relative measure, not a parity claim. A sample A program runs in `sy-key` with one
stand-in sample for every layer. Default OFF: nothing in the plain census changes.

    python tools/lle_smp_census.py run --work W --images target/golden --backup BK.ns4b \
        --bin target/release --sample target/golden/arm/sample.nsmp4 \
        --ranking docs/research/data/program-ranking.csv \
        --causes docs/research/data/lle-silent-causes.csv --only piano,scenario --jobs 3
    python tools/lle_smp_census.py collect --work W \
        --ranking docs/research/data/program-ranking.csv \
        --causes docs/research/data/lle-silent-causes.csv --only piano,scenario \
        --out docs/research/data/lle-smp-census.csv

Worlds and native renders live under `W/smp/`, apart from the plain census. A failed child leaves
no `done` marker, so a rerun retries it. The 148 MB `.npno` is copied into the world for the run
and deleted after it. The CSV holds names, statuses and dB numbers only (D20, D128).
Provenance: EMPIRICAL (one deterministic run).
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lle_census_routing as routing
import lle_parity_census as c
import lle_program_census as census
import lle_silent_causes as lsc
import program_expect as pe

TAG = "smp"
COLUMNS = [
    "entry",
    "name",
    "scenario",
    "piano_member",
    "status",
    "lane_peak_dbfs",
    "lane_rms_dbfs",
    "native_peak_dbfs",
    "native_rms_dbfs",
    "lle_host_peak_dbfs",
    "level_delta_lane_db",
    "worst_band",
    "worst_band_delta_db",
    "envelope_corr",
    "cause",
]


def smp_work(work: Path) -> Path:
    """Own subdirectory of `--work`: worlds, renders and markers stay apart from the plain run."""
    return work / "smp"


def route_of(world: Path) -> dict:
    return json.loads((world / "route.json").read_text())


def run_program(args: argparse.Namespace, prog: dict) -> None:
    import make_program_eeprom as mpe

    sid = census.slug(prog["entry"])
    world = args.work / sid
    if (world / "done").exists():
        return
    pfile = args.work / "progs" / f"{sid}.ns4p"
    pfile.parent.mkdir(parents=True, exist_ok=True)
    ns4 = args.bin / "ns4"
    subprocess.run(
        [str(ns4), "backup", args.backup, "--extract", prog["entry"], str(pfile)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    d = pe.decode(ns4, pfile)
    layers = lsc.layer_kinds(d, pe.expect(d, 60))
    scenario, reason = routing.scenario_for(layers)
    if scenario == "sy-key" and args.sample is None:
        raise SystemExit(f"{prog['entry']}: sy-key needs --sample (stand-in sample)")
    eeprom = mpe.make_image(
        (args.images / "arm" / "eeprom.bin").read_bytes(), pfile.read_bytes(), pfile.stem
    )
    census.setup_world(world, args.images, eeprom, args.sample)
    lane = {**census.lane_of(prog, scenario), "ticks": routing.ticks_for(scenario)}
    nat = args.work / "native"
    nat.mkdir(exist_ok=True)
    log = ""
    failed: list[str] = []
    for v, flags in (("def", []), ("all", ["--firmware-all", "--firmware-routing"])):
        cmd = c.native_render_command(
            args.bin, lane, args.backup, nat / f"{c.stem(prog['entry'])}_{v}.wav", flags
        )
        cp = subprocess.run(cmd, check=False, capture_output=True, text=True)
        if cp.returncode:
            failed.append(f"native render {v} exit {cp.returncode}")
        log = log or cp.stdout
    member = routing.piano_member(log) if scenario == "smp-key" else None
    route = {"scenario": scenario, "reason": reason, "piano_member": member, "layers": layers}
    (world / "route.json").write_text(json.dumps(route))
    npno = world / "arm" / "piano.npno"
    try:
        if scenario == "smp-key" and member is not None:
            subprocess.run(
                [str(ns4), "backup", args.backup, "--extract", member, str(npno)],
                check=True,
                stdout=subprocess.DEVNULL,
            )
        if scenario != "smp-key" or member is not None:
            wav_dir = c.fresh_dir(world / f"wav_{TAG}")
            cmd = c.golden_command(
                str(args.bin / "lle_golden"), world, scenario, lane["ticks"], wav_dir
            )
            with (world / f"log_{TAG}.txt").open("w") as fh:
                cp = subprocess.run(
                    cmd, check=False, stdout=fh, stderr=subprocess.STDOUT, env=dict(os.environ)
                )
            if cp.returncode:
                failed.append(f"lle_golden exit {cp.returncode}")
    finally:
        npno.unlink(missing_ok=True)
    if failed:
        raise SystemExit(f"{prog['entry']}: {'; '.join(failed)} (no done marker, rerun retries)")
    (world / "done").write_text("ok\n")


def status_of_row(route: dict, row: dict | None) -> str:
    """`compared`, `audible_no_compare`, `lle_silent`; `no_npno` when the piano did not resolve."""
    if route["scenario"] == "smp-key" and route["piano_member"] is None:
        return "no_npno"
    if row is None:
        return "not_run"
    return census.status_of(row)


def cause_of(route: dict, status: str) -> str:
    if status == "no_npno":
        return "program's piano layer A does not resolve to a .npno of the backup"
    if status == "compared":
        tail = {
            "smp-key": "SMP bus tap stand-in: presence and relative level only",
            "sy-key": "stand-in sample, not a parity claim",
            "pno-key": "PNO lane comparison, no stand-in",
        }[route["scenario"]]
        return f"compared in {route['scenario']}; {tail}"
    if status == "audible_no_compare":
        return f"audible in {route['scenario']} but no band comparison"
    if status == "lle_silent":
        return f"{route['scenario']}: lane silent in the LLE"
    return "not run"


def collect_row(work: Path, prog: dict) -> dict | None:
    world = work / census.slug(prog["entry"])
    if not (world / "route.json").exists():
        return None
    route = route_of(world)
    scenario = route["scenario"]
    ticks = routing.ticks_for(scenario)
    lane = {**census.lane_of(prog, scenario), "ticks": ticks}
    raw = c.collect_lane(work, lane, TAG)
    row = census.row_numbers(work, prog, scenario, TAG) if raw else None
    status = status_of_row(route, row)
    chip = census.LANE_CHIP_NAME[scenario]
    cmp_lane = ((raw or {}).get("compare_lane") or {}).get("def") or {}
    out = {
        "entry": prog["entry"],
        "name": Path(prog["entry"]).stem,
        "scenario": scenario,
        "piano_member": route["piano_member"] or "",
        "status": status,
        "lane_peak_dbfs": (raw or {}).get("chips", {}).get(chip, {}).get("peak_dbfs"),
        "lane_rms_dbfs": (cmp_lane.get("lle") or {}).get("rms_db"),
        "native_peak_dbfs": (raw or {}).get("native_peak_dbfs"),
        "native_rms_dbfs": (cmp_lane.get("core") or {}).get("rms_db"),
        "lle_host_peak_dbfs": (raw or {}).get("host_peak_dbfs"),
        "level_delta_lane_db": (row or {}).get("level_delta_lane_db"),
        "worst_band": (row or {}).get("worst_band"),
        "worst_band_delta_db": (row or {}).get("worst_band_delta_db"),
        "envelope_corr": (row or {}).get("envelope_corr"),
        "cause": cause_of(route, status),
    }
    return {
        k: (round(v, 1) if isinstance(v, float) and k != "envelope_corr" else v)
        for k, v in out.items()
    }


def wanted(args: argparse.Namespace) -> list[dict]:
    keep = set(routing.selected_entries(args.causes, set(args.only.split(","))))
    return [p for p in census.read_programs(args.ranking) if p["entry"] in keep][: args.limit]


def cmd_collect(args: argparse.Namespace) -> int:
    rows = [r for r in (collect_row(args.work, p) for p in wanted(args)) if r]
    rows.sort(key=lambda r: (r["scenario"], r["status"], r["entry"]))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=COLUMNS, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)
    print(f"{args.out}: {len(rows)} rows")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r, k = sub.add_parser("run"), sub.add_parser("collect")
    for p in (r, k):
        p.add_argument("--work", type=Path, required=True)
        p.add_argument("--ranking", type=Path, required=True, help="program-ranking.csv")
        p.add_argument("--causes", type=Path, required=True, help="lle-silent-causes.csv")
        p.add_argument("--only", default="piano,scenario", help="`primary` values to run")
        p.add_argument("--limit", type=int)
    r.add_argument("--images", type=Path, required=True)
    r.add_argument("--backup", required=True)
    r.add_argument("--bin", type=Path, required=True)
    r.add_argument("--sample", type=Path, help="stand-in sample for sy-key")
    r.add_argument("--jobs", type=int, default=2)
    k.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    ns.work = smp_work(ns.work)
    if ns.cmd == "collect":
        return cmd_collect(ns)
    with ThreadPoolExecutor(ns.jobs) as ex:
        list(ex.map(lambda p: run_program(ns, p), wanted(ns)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
