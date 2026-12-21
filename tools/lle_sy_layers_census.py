#!/usr/bin/env python3
"""Opt-in `syl` census config: play the sample B/C programs with the SY layer routes on.

`lle_program_census.py` plays a program with a Sample layer in `sy-key`, where the SY frame is
read for words 0 and 1 (layer A) only; layers B and C write words 2 to 5 and reach no bus
(`docs/research/sample-sy-slots.md`). With `NS4_LLE_SY_LAYERS=1` the golden harness routes those
words to FX1 (`lle_system::enable_sy_layer_routes`, D310, D350). This tool runs the 41 programs
of `lle-silent-causes.csv` with `primary = sample_bc` twice in `sy-key` (the flag off, tag `sy0`,
and on, tag `syl`) and compares the host buffer of the `syl` run with the native render of the
same note (key 60, velocity 100, held 12,000 ticks).

    uv run --with unicorn --with capstone python tools/lle_sy_layers_census.py run \
        --work W --images target/golden --backup BK.ns4b \
        --bin target/release --ranking docs/research/data/program-ranking.csv \
        --causes docs/research/data/lle-silent-causes.csv --jobs 4
    python tools/lle_sy_layers_census.py collect --work W \
        --ranking docs/research/data/program-ranking.csv \
        --causes docs/research/data/lle-silent-causes.csv \
        --out docs/research/data/lle-sy-layers-census.csv

Default OFF and separate from the plain census: `lle_program_census.plan` is not touched, so the
plain census output is unchanged (`tools/tests/test_lle_sy_layers_census.py` pins its plan and
group order). One stand-in sample is bound to every Sample layer, no piano is bound, and the
boot log is the generic one unless `--program-boot-log` captures it with the program in the
EEPROM (the replayed log is what carries the program's own DSP words), so levels are presence
and relative numbers, not parity claims.
The CSV holds names, statuses and dB numbers only (D20, D128). Provenance: EMPIRICAL.
"""

from __future__ import annotations

import argparse
import csv
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lle_parity_census as c
import lle_program_census as census
import numpy as np

#: Environment of the opt-in config (`crates/nord-sharc/src/runner/lle_system.rs`).
SY_LAYERS_ENV = {"NS4_LLE_SY_LAYERS": "1"}
#: `(tag, env)` of the two runs: flag off (control) and flag on.
RUNS = (("sy0", {}), ("syl", SY_LAYERS_ENV))
SCENARIO = "sy-key"
TAG = "syl"
CONTROL_TAG = "sy0"
PRIMARY = "sample_bc"
COLUMNS = [
    "entry",
    "name",
    "sample_layers",
    "other_layers",
    "status",
    "host_peak_dbfs",
    "host_rms_dbfs",
    "host_peak_off_dbfs",
    "boot_log",
    "flag_effect",
    "bc_added_rms_dbfs",
    "native_peak_dbfs",
    "native_rms_dbfs",
    "peak_native_minus_lle_db",
    "rms_native_minus_lle_db",
    "level_delta_host_db",
    "host_hash_on",
    "host_hash_off",
    "worst_band",
    "worst_band_delta_db",
    "envelope_corr",
    "cause",
]


def cause_programs(causes: Path, primary: str = PRIMARY) -> dict[str, dict]:
    """`entry -> {name, layers}` of the rows of the cause CSV whose `primary` is `primary`."""
    with causes.open(encoding="utf-8", newline="") as fh:
        return {r["entry"]: r for r in csv.DictReader(fh) if r["primary"] == primary}


def split_layers(layers: str) -> tuple[str, str]:
    """`synth_a:Sample;piano_a:piano` -> (`A+B`, `piano_a`): sample letters and other layers."""
    samples, others = [], []
    for item in filter(None, layers.split(";")):
        name, _, kind = item.partition(":")
        if kind == "Sample":
            samples.append(name.removeprefix("synth_").upper())
        else:
            others.append(name)
    return "+".join(samples), "+".join(others)


_HOST_HASH = re.compile(r"^\S+ host\s+\w+\s+hash=(\w+)", re.M)


def host_hash(log: Path) -> str | None:
    """Digest of the host buffer in a `lle_golden` log (`None` when the log or line is absent)."""
    if not log.exists():
        return None
    m = _HOST_HASH.search(log.read_text())
    return m.group(1) if m else None


def gap(native: float | None, lle: float | None) -> float | None:
    """Native minus LLE in dB, `None` when either side is missing (positive: native is louder)."""
    return None if native is None or lle is None else native - lle


def residual_rms_db(on: np.ndarray, off: np.ndarray) -> float | None:
    """RMS in dBFS of `on - off` over their common length; `None` for no signal or no overlap.

    The flag-on run minus the flag-off run is what the layer B/C routes add at the host (the
    rest of the world is identical, the boot is deterministic), so it is a presence number for
    layers B and C alone. The FX chain is not linear, so it is not a per-layer level.
    """
    n = min(len(on), len(off))
    if n == 0:
        return None
    rms = float(np.sqrt(np.mean((on[:n].astype(np.float64) - off[:n].astype(np.float64)) ** 2)))
    return None if rms <= 0 else 20.0 * float(np.log10(rms))


def added_rms_db(work: Path, sid: str) -> float | None:
    """`residual_rms_db` of the host WAVs of the two runs of one program."""
    name = f"{SCENARIO}_{census.TICKS[SCENARIO]}.wav"
    paths = [work / sid / f"wav_{tag}" / name for tag in (TAG, CONTROL_TAG)]
    if not all(p.exists() for p in paths):
        return None
    on, off = (c.cc.to_mono(c.read_wav(p.read_bytes())[0]) for p in paths)
    return residual_rms_db(np.asarray(on), np.asarray(off))


def flag_effect(work: Path, sid: str) -> str:
    """`changes_host` when the host digest differs between flag off and on, else `no_change`."""
    on = host_hash(work / sid / f"log_{TAG}.txt")
    off = host_hash(work / sid / f"log_{CONTROL_TAG}.txt")
    if on is None or off is None:
        return "unknown"
    return "changes_host" if on != off else "no_change"


def wanted(args: argparse.Namespace) -> list[dict]:
    keep = cause_programs(args.causes)
    return [p for p in census.read_programs(args.ranking) if p["entry"] in keep][: args.limit]


def capture_boot_log(args: argparse.Namespace, world: Path) -> None:
    """Replace the generic boot log by one captured with this program in the EEPROM.

    The replayed `boot_log.jsonl` holds the boot-time DSP words of the program that was in the
    EEPROM when it was captured (`docs/research/lle-synth-layer-gain-path.md` s1 row 5); the
    ARM of the run does not send them again. Opt-in (`--program-boot-log`, about 45 s each).
    """
    out = world / "bootcap"
    cmd = [
        sys.executable,
        str(Path(__file__).parent / "arm_bulk_tables.py"),
        "capture",
        str(args.images / "arm" / "bank0_CODE.bin"),
        str(args.images / "arm" / "bank0_SRAM.bin"),
        "--out",
        str(out),
        "--eeprom",
        str(world / "arm" / "eeprom-sample.bin"),
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    shutil.copy(out / "boot_log.jsonl", world / "boot_log.jsonl")
    shutil.rmtree(out)
    (world / "boot_kind").write_text("program\n")


def boot_kind(world: Path) -> str:
    """`program` when the world replays its own boot log, else `generic`."""
    f = world / "boot_kind"
    return f.read_text().strip() if f.exists() else "generic"


def run_program(args: argparse.Namespace, prog: dict) -> None:
    import make_program_eeprom as mpe

    sid = census.slug(prog["entry"])
    world = args.work / sid
    if (world / "done_syl").exists():
        return
    pfile = args.work / "progs" / f"{sid}.ns4p"
    pfile.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [str(args.bin / "ns4"), "backup", args.backup, "--extract", prog["entry"], str(pfile)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    eeprom = mpe.make_image(
        (args.images / "arm" / "eeprom.bin").read_bytes(), pfile.read_bytes(), pfile.stem
    )
    census.setup_world(world, args.images, eeprom, args.sample)
    if args.program_boot_log:
        capture_boot_log(args, world)
    lane = census.lane_of(prog, SCENARIO)
    for tag, env in RUNS:
        wav_dir = c.fresh_dir(world / f"wav_{tag}")
        cmd = c.golden_command(
            str(args.bin / "lle_golden"), world, SCENARIO, lane["ticks"], wav_dir
        )
        with (world / f"log_{tag}.txt").open("w") as fh:
            subprocess.run(
                cmd, check=False, stdout=fh, stderr=subprocess.STDOUT, env=dict(os.environ, **env)
            )
    nat = args.work / "native"
    nat.mkdir(exist_ok=True)
    out = nat / f"{c.stem(prog['entry'])}_def.wav"
    if not out.exists():
        cmd = c.native_render_command(args.bin, lane, args.backup, out, [])
        subprocess.run(cmd, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    (world / "done_syl").write_text("ok\n")


def status_of(on: dict | None, off: dict | None) -> str:
    """`compared` (host audible and band comparison), `audible_no_compare`, `lle_silent`.

    `on` and `off` are `census.row_numbers` rows of the flag-on and flag-off runs. A row that the
    flag did not change (same host peak) is still `compared` when layer A sounds in `sy-key`: the
    delta of the flag is the `host_peak_off_dbfs` column, not the status.
    """
    if on is None:
        return "not_run"
    return census.status_of(on)


def cause_of(
    status: str, on: dict | None, off: dict | None, others: str, effect: str = "changes_host"
) -> str:
    if status == "not_run":
        return "not run"
    if status != "lle_silent" and effect == "no_change":
        return "SY layer routes leave the host bit-identical (B/C voice not heard, cause open)" + (
            "; native also plays " + others if others else ""
        )
    gap = "; native also plays " + others if others else ""
    if status == "lle_silent":
        return "sy-key with SY layer routes: host silent in the LLE" + gap
    delta = ""
    if off is not None and on is not None:
        a, b = on["lle_host_peak_dbfs"], off["lle_host_peak_dbfs"]
        if a is not None and b is not None:
            delta = f"; flag on {a - b:+.1f} dB re flag off at the host"
        elif a is not None:
            delta = "; silent with the flag off"
    return "stand-in sample, presence and relative level only" + delta + gap


def collect_row(work: Path, prog: dict, cause_row: dict) -> dict | None:
    world = work / census.slug(prog["entry"])
    if not (world / "done_syl").exists():
        return None
    on = census.row_numbers(work, prog, SCENARIO, TAG)
    off = census.row_numbers(work, prog, SCENARIO, CONTROL_TAG)
    raw = c.collect_lane(work, census.lane_of(prog, SCENARIO), TAG)
    host = ((raw or {}).get("compare_host") or {}).get("def") or {}
    samples, others = split_layers(cause_row["layers"])
    status = status_of(on, off)
    effect = flag_effect(work, census.slug(prog["entry"]))
    out = {
        "entry": prog["entry"],
        "name": Path(prog["entry"]).stem,
        "sample_layers": samples,
        "other_layers": others,
        "status": status,
        "host_peak_dbfs": (on or {}).get("lle_host_peak_dbfs"),
        "host_rms_dbfs": (host.get("lle") or {}).get("rms_db"),
        "host_peak_off_dbfs": (off or {}).get("lle_host_peak_dbfs"),
        "boot_log": boot_kind(world),
        "flag_effect": effect,
        "bc_added_rms_dbfs": added_rms_db(work, census.slug(prog["entry"])),
        "native_peak_dbfs": (on or {}).get("native_peak_dbfs"),
        "native_rms_dbfs": (host.get("core") or {}).get("rms_db"),
        "peak_native_minus_lle_db": gap(
            (on or {}).get("native_peak_dbfs"), (on or {}).get("lle_host_peak_dbfs")
        ),
        "rms_native_minus_lle_db": gap(
            (host.get("core") or {}).get("rms_db"), (host.get("lle") or {}).get("rms_db")
        ),
        "level_delta_host_db": (on or {}).get("level_delta_host_db"),
        "host_hash_on": host_hash(work / census.slug(prog["entry"]) / f"log_{TAG}.txt"),
        "host_hash_off": host_hash(work / census.slug(prog["entry"]) / f"log_{CONTROL_TAG}.txt"),
        "worst_band": (on or {}).get("worst_band"),
        "worst_band_delta_db": (on or {}).get("worst_band_delta_db"),
        "envelope_corr": (on or {}).get("envelope_corr"),
        "cause": cause_of(status, on, off, others, effect),
    }
    return {
        k: (round(v, 1) if isinstance(v, float) and k != "envelope_corr" else v)
        for k, v in out.items()
    }


def cmd_collect(args: argparse.Namespace) -> int:
    causes = cause_programs(args.causes)
    rows = [r for r in (collect_row(args.work, p, causes[p["entry"]]) for p in wanted(args)) if r]
    rows.sort(key=lambda r: (r["status"], r["name"]))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=COLUMNS, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)
    print(f"{args.out}: {len(rows)} rows")
    return 0


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r, k = sub.add_parser("run"), sub.add_parser("collect")
    for p in (r, k):
        p.add_argument("--work", type=Path, required=True)
        p.add_argument("--ranking", type=Path, required=True, help="program-ranking.csv")
        p.add_argument("--causes", type=Path, required=True, help="lle-silent-causes.csv")
        p.add_argument("--limit", type=int, help="first N programs (smoke test)")
    r.add_argument("--images", type=Path, required=True)
    r.add_argument("--backup", required=True)
    r.add_argument("--bin", type=Path, required=True)
    r.add_argument("--sample", type=Path, help="stand-in sample file for sy-key")
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument(
        "--program-boot-log",
        action="store_true",
        help="capture the boot log with each program in the EEPROM (default: the generic log)",
    )
    k.add_argument("--out", type=Path, required=True)
    return ap


def main(argv: list[str] | None = None) -> int:
    ns = build_parser().parse_args(argv)
    if ns.cmd == "collect":
        return cmd_collect(ns)
    with ThreadPoolExecutor(ns.jobs) as ex:
        list(ex.map(lambda p: run_program(ns, p), wanted(ns)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
