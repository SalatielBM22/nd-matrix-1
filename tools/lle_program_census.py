#!/usr/bin/env python3
"""Per-program core-versus-LLE census over the factory bank (derived numbers only).

Extends `lle_parity_census.py` (one program per lane) to every factory program: for each one it
runs `lle_golden` (real ARM + SHARC images, one held note 60 velocity 100) and `ns4 render-patch`
(native core, same note), then reduces `compare_core_lle` to one CSV row: worst band delta,
level delta, onset delta, decay delta, engine type, FX on or off.

    python tools/lle_program_census.py run --work W --images target/lle_img --backup BK.ns4b \
        --bin target/release --csv docs/research/data/program-ranking.csv [--jobs 4]
    python tools/lle_program_census.py collect --work W \
        --csv docs/research/data/program-ranking.csv \
        --out docs/research/data/lle-program-census.csv

Scenarios per program (`plan`): `pno-key` for every program (organ and synth voices are PNO
jobs, tag `plain`; organ programs also tag `route`, the opt-in stand-ins of the lane census) and
`sy-key` for programs with a sample layer (one stand-in sample for every layer, so a sample row
is never a parity claim). Piano programs need a per-program 148 MB piano library and the SMP bus
tap; they are not run here (`smp-key` stays with `lle_parity_census.py`).

`tap` (opt-in `--tap`, `NS4_LLE_SYNTH_TAP=1`): programs with a synth layer get a third job,
`pno-key` with the synth voice tap of `lle_golden` (unity-gain stand-in, ASSUMED: only shape is
meaningful, peaks and levels are NOT parity numbers and do not rank programs;
`docs/research/lle-synth-tap-census.md`).
The lane is then `pno2` (the tone chip that carries the voice records), not `pno1`. `--tap-only`
runs only that job; `--only-csv F --only-primary synth_tap` restricts the program list to the
rows of `lle-silent-causes.csv` with that primary cause.

Firmware images, programs and WAVs stay in the work dir; the CSV holds numbers only (D20, D128).
Provenance: EMPIRICAL (measurement script). The cause strings in `cause` are mapped from the
existing research notes (`lle-parity-census.md`), not diagnosed per program (ASSUMED).
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lle_parity_census as c
from lle_parity_lanes import ROUTE_ENV

#: Stand-in sample bound for the `sy-key` scenario (`golden-audio.md` s13), a backup member.
STAND_IN_SAMPLE = "Samp Lib/Accordion_Harm/Carina Accordion 1_PS 4.1.nsmp4"
TICKS = {"pno-key": 12000, "sy-key": 12000}
BANDS = ("sub", "low", "mid", "high", "air")
FX_BLOCKS = ("amp_eq", "comp", "delay", "mod1", "mod2", "reverb")
#: Chip dirs shared by symlink (read only); arm files and eeprom are per program.
SHARED = ("FX", "ORG", "PNO", "SMP", "SY")


def slug(entry: str) -> str:
    """Directory-safe id of a backup entry (`Bank_A__12dB_Sweep`)."""
    p = Path(entry)
    return re.sub(r"[^A-Za-z0-9]+", "_", f"{p.parent.name}__{p.stem}").strip("_")


def engine_of(engines: str) -> str:
    """Engine type label of the census CSV (`organ`, `piano`, `synth`, `sample`, joined by +)."""
    return engines or "none"


#: Environment of the `tap` config: the opt-in synth voice tap of `lle_golden` (default off).
TAP_ENV = {"NS4_LLE_SYNTH_TAP": "1"}
#: Chip that carries the synth voice records, compared in the `tap` config.
TAP_CHIP = "pno2"


def plan(engines: str, tap: bool = False, tap_only: bool = False) -> list[tuple[str, str]]:
    """`(scenario, tag)` jobs for a program with these engines. `tap` adds the synth-tap job to
    programs with a synth or sample layer; `tap_only` returns just that job (empty without one)."""
    parts = set(engines.split("+"))
    # the census engine label `sample` also covers programs that mix a Sample layer with Analog,
    # FM or Wavetable layers on the same synth chip, so it gets the tap job too
    has_synth = bool(parts & {"synth", "sample"})
    tap_jobs = [("pno-key", "tap")] if (tap or tap_only) and has_synth else []
    if tap_only:
        return tap_jobs
    jobs = [("pno-key", "plain")]
    if "organ" in parts:
        jobs.append(("pno-key", "route"))
    if "sample" in parts:
        jobs.append(("sy-key", "sy"))
    return jobs + tap_jobs


def fx_enabled(decoded: dict, engines: str) -> list[str]:
    """Enabled FX blocks of the sections the program uses (organ, piano `fx_a`, synth `fx_a`)."""
    parts = set(engines.split("+"))
    blocks = []
    if "organ" in parts:
        blocks.append(decoded.get("organ", {}).get("fx", {}))
    if "piano" in parts:
        blocks.append(decoded.get("piano", {}).get("fx_a", {}))
    if parts & {"synth", "sample"}:
        blocks.append(decoded.get("synth", {}).get("fx_a", {}))
    on = {
        k for b in blocks for k in FX_BLOCKS if isinstance(b.get(k), dict) and b[k].get("enabled")
    }
    return [k for k in FX_BLOCKS if k in on]


def read_programs(csv_path: Path) -> list[dict]:
    with csv_path.open() as fh:
        return [
            {"entry": r["entry"], "engines": r["engines"], "sample_layers": r["sample_layers"]}
            for r in csv.DictReader(fh)
        ]


def only_entries(csv_path: Path, primary: str) -> set[str]:
    """Entries of `lle-silent-causes.csv` whose `primary` cause is `primary`."""
    with csv_path.open() as fh:
        return {r["entry"] for r in csv.DictReader(fh) if r["primary"] == primary}


def lane_of(prog: dict, scenario: str, tag: str = "plain") -> dict:
    lane = {
        "id": slug(prog["entry"]),
        "engine": engine_of(prog["engines"]),
        "entry": prog["entry"],
        "scenario": scenario,
        "ticks": TICKS[scenario],
        "f0": 261.6256,
    }
    if tag == "tap":
        lane["chip"] = TAP_CHIP
    return lane


def setup_world(world: Path, images: Path, eeprom: bytes, sample: Path | None) -> None:
    (world / "arm").mkdir(parents=True, exist_ok=True)
    for s in SHARED:
        if not (world / s).exists():
            (world / s).symlink_to((images / s).resolve())
    for f in ("boot_log.jsonl",):
        shutil.copy(images / f, world / f)
    for f in ("bank0_CODE.bin", "bank0_SRAM.bin"):
        if not (world / "arm" / f).exists():
            (world / "arm" / f).symlink_to((images / "arm" / f).resolve())
    for name in ("eeprom-organ.bin", "eeprom-sample.bin", "eeprom-piano.bin"):
        (world / "arm" / name).write_bytes(eeprom)
    if sample is not None:
        shutil.copy(sample, world / "arm" / "sample.nsmp4")


def job_done(world: Path, tag: str) -> bool:
    """A job is done by its own marker; the old whole-program `done` covers the three
    original jobs (`plain`, `route`, `sy`), never `tap`."""
    return (world / f"done_{tag}").exists() or (tag != "tap" and (world / "done").exists())


def native_stamp(deps: list[Path]) -> str:
    """Identity of the renderer and the backup a native WAV comes from: path, size and mtime."""
    parts = []
    for d in deps:
        st = d.stat()
        parts.append(f"{d.resolve()}:{st.st_size}:{st.st_mtime_ns}")
    return "\n".join(parts)


def native_current(out: Path, deps: list[Path]) -> bool:
    """A native WAV is reused only when its `.src` stamp equals the stamp of this run's `ns4`
    and backup, so a rebuilt `ns4` or another bank re-renders both sides."""
    stamp = out.with_suffix(".src")
    if not out.exists() or not stamp.exists() or not all(d.exists() for d in deps):
        return False
    return stamp.read_text() == native_stamp(deps)


def render_native(cmd: list[str], out: Path, deps: list[Path]) -> bool:
    """Runs the native render. The old WAV and its stamp are removed first, and the stamp is
    written only when the renderer exits 0 and wrote the WAV, so a failed render never leaves
    stale audio that looks current."""
    out.unlink(missing_ok=True)
    out.with_suffix(".src").unlink(missing_ok=True)
    cp = subprocess.run(cmd, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if cp.returncode != 0 or not out.exists():
        out.unlink(missing_ok=True)
        return False
    out.with_suffix(".src").write_text(native_stamp(deps))
    return True


def run_program(args: argparse.Namespace, prog: dict) -> None:
    import make_program_eeprom as mpe

    sid = slug(prog["entry"])
    world = args.work / sid
    jobs = [j for j in plan(prog["engines"], args.tap, args.tap_only) if not job_done(world, j[1])]
    if not jobs:
        return
    pfile = args.work / "progs" / f"{sid}.ns4p"
    pfile.parent.mkdir(parents=True, exist_ok=True)
    ns4 = str(args.bin / "ns4")
    subprocess.run(
        [ns4, "backup", args.backup, "--extract", prog["entry"], str(pfile)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    eeprom = mpe.make_image(
        (args.images / "arm" / "eeprom.bin").read_bytes(), pfile.read_bytes(), pfile.stem
    )
    setup_world(world, args.images, eeprom, args.sample)
    for scenario, tag in jobs:
        lane = lane_of(prog, scenario, tag)
        wav_dir = c.fresh_dir(world / f"wav_{tag}")
        cmd = c.golden_command(
            str(args.bin / "lle_golden"), world, scenario, lane["ticks"], wav_dir
        )
        extra = {"route": ROUTE_ENV, "tap": TAP_ENV}.get(tag, {})
        env = dict(os.environ, **extra)
        with (world / f"log_{tag}.txt").open("w") as fh:
            subprocess.run(cmd, check=False, stdout=fh, stderr=subprocess.STDOUT, env=env)
    nat = args.work / "native"
    nat.mkdir(exist_ok=True)
    lane = lane_of(prog, "pno-key")
    deps = [args.bin / "ns4", Path(args.backup)]
    for v, flags in (("def", []), ("all", ["--firmware-all", "--firmware-routing"])):
        out = nat / f"{c.stem(prog['entry'])}_{v}.wav"
        if native_current(out, deps):
            continue
        cmd = c.native_render_command(args.bin, lane, args.backup, out, flags)
        render_native(cmd, out, deps)
    for _, tag in jobs:
        (world / f"done_{tag}").write_text("ok\n")


def decay_delta_db(rep: dict) -> float | None:
    """Release shape: (core last block - first block) minus the same for the LLE, dB."""
    rel = rep.get("release") if rep else None
    if not rel or not rel.get("core") or not rel.get("lle"):
        return None
    cb, lb = rel["core"]["blocks_db"], rel["lle"]["blocks_db"]
    return (cb[-1] - cb[0]) - (lb[-1] - lb[0])


def cause_of(row: dict) -> str:
    """Cause hypothesis mapped from `lle-parity-census.md` (ASSUMED; not a per-program proof)."""
    eng, scen = row["engine"], row["scenario"]
    parts = set(eng.split("+"))
    if row.get("config") == "tap":
        if not row["lle_host_audible"] and not row["lle_lane_audible"]:
            return "silent even with the synth tap (arp clock, boot recall or unknown; ns4-y6wg)"
        return (
            "synth tap stand-in, unity gain (ASSUMED): shape only, levels are not parity (ns4-y6wg)"
        )
    if not row["lle_host_audible"] and not row["lle_lane_audible"]:
        if scen == "sy-key":
            return "sample layer B/C or stand-in sample: SY routes silent (ns4-jejc)"
        if "synth" in parts and "organ" not in parts:
            return "LLE synth lane silent: voice record to tap step missing (OQ70, ns4-y6wg)"
        if parts <= {"piano"}:
            return "piano needs smp-key + SMP bus tap + own npno: not run (ns4-d83b)"
        return "LLE lane silent at pno1 (no stage reaches the tap)"
    if not row["lle_host_audible"]:
        return "host silent: FX stage chain not installed in the plain config (ns4-xic0)"
    if "organ" in parts:
        return (
            "organ: LLE lane lacks percussion and key click above 2 kHz; host gap is the "
            "missing FX and master (ns4-7hud, ns4-xic0)"
        )
    if scen == "sy-key":
        return "stand-in sample, not a parity claim (ns4-jejc)"
    return "host gap = FX chain and master missing in LLE (ns4-xic0, ns4-f9dk)"


#: A band counts toward the worst band delta only when the louder side is above this level, dB
#: (ASSUMED convention: below it both renders are at the noise floor of the capture).
BAND_FLOOR_DB = -80.0


def worst_band(rep: dict) -> tuple[str | None, float | None]:
    """Band with the largest |LLE minus native| among bands whose louder side is audible."""
    best: tuple[str | None, float | None] = (None, None)
    for name, b in (rep.get("bands_db") or {}).items():
        if max(b["core"], b["lle"]) < BAND_FLOOR_DB:
            continue
        d = float(b["lle"] - b["core"])
        if best[1] is None or abs(d) > abs(best[1]):
            best = (name, d)
    return best


def lane_chip(lane: dict) -> str:
    """Chip the lane is compared at: the scenario's own, or `pno2` for the tap config."""
    return lane.get("chip", c.LANE_CHIP[lane["scenario"]])


def full_metrics(work: Path, lane: dict, tag: str, use_lane: bool) -> dict:
    """Onset (LLE key-to-sound minus native, ms), decay delta and worst band of the full report."""
    wav_dir = work / lane["id"] / f"wav_{tag}"
    sc, ticks = lane["scenario"], lane["ticks"]
    chip = f"{sc}_{ticks}_{lane_chip(lane)}.wav" if sc in c.LANE_CHIP else None
    lle = wav_dir / (chip if use_lane and chip else f"{sc}_{ticks}.wav")
    core = work / "native" / f"{c.stem(lane['entry'])}_def.wav"
    none = {"onset": None, "decay": None, "band": None, "band_delta": None}
    if not lle.exists() or not core.exists():
        return none
    on, off = c.note_times_s(ticks)
    ca, cr = c.read_wav(core.read_bytes())
    la, lr = c.read_wav(lle.read_bytes())
    rep = c.cc.compare(
        c.cc.to_mono(ca),
        c.cc.to_mono(la),
        lle_rate=float(lr),
        core_rate=int(cr),
        lle_on=on,
        core_off=min(0.25, off - on),
        lle_off=off,
        f0=lane["f0"],
    )
    if "error" in rep:
        return none
    lc, cl = rep["lle"]["latency_ms"], rep["core"]["latency_ms"]
    band, delta = worst_band(rep)
    return {
        "onset": None if lc is None or cl is None else lc - cl,
        "decay": decay_delta_db(rep),
        "band": band,
        "band_delta": delta,
    }


def row_numbers(work: Path, prog: dict, scenario: str, tag: str) -> dict | None:
    """One CSV row from `collect_lane` (the lane census reducer) plus the program-level columns."""
    lane = lane_of(prog, scenario, tag)
    r = c.collect_lane(work, lane, tag)
    if r is None:
        return None
    lane_cmp = r["compare_lane"].get("def") or {}
    host_cmp = r["compare_host"].get("def") or {}
    use = lane_cmp if lane_cmp and "error" not in lane_cmp else host_cmp
    held = lambda d: None if not d or "held_rms_diff_db" not in d else -d["held_rms_diff_db"]  # noqa: E731
    fm = full_metrics(work, lane, tag, bool(lane_cmp))
    out = {
        "entry": prog["entry"],
        "onset_delta_ms": fm["onset"],
        "decay_delta_db": fm["decay"],
        "engine": lane["engine"],
        "scenario": scenario,
        "config": tag,
        "lle_host_audible": r["host_audible"],
        "lle_lane_audible": lane_chip(lane) in r["chips_audible"],
        "native_peak_dbfs": r["native_peak_dbfs"],
        "lle_host_peak_dbfs": r["host_peak_dbfs"],
        "worst_band": fm["band"],
        "worst_band_delta_db": fm["band_delta"],
        "shape_err_db": use.get("shape_mean_abs_db"),
        "level_delta_lane_db": held(lane_cmp),
        "level_delta_host_db": held(host_cmp),
        "level_delta_lane_all_db": held(r["compare_lane"].get("all") or {}),
        "envelope_corr": use.get("envelope_corr"),
    }
    out["cause"] = cause_of(out)
    return out


COLUMNS = [
    "rank",
    "entry",
    "engine",
    "fx_on",
    "scenario",
    "config",
    "status",
    "worst_band",
    "worst_band_delta_db",
    "shape_err_db",
    "level_delta_lane_db",
    "level_delta_host_db",
    "level_delta_lane_all_db",
    "onset_delta_ms",
    "decay_delta_db",
    "envelope_corr",
    "native_peak_dbfs",
    "lle_host_peak_dbfs",
    "cause",
]


def status_of(row: dict) -> str:
    if row["lle_lane_audible"] or row["lle_host_audible"]:
        return "compared" if row["worst_band_delta_db"] is not None else "audible_no_compare"
    return "lle_silent"


GROUP_ORDER = {
    ("pno-key", "plain"): 0,
    ("pno-key", "route"): 1,
    ("sy-key", "sy"): 2,
    ("pno-key", "tap"): 3,
}


def rank_rows(rows: list[dict]) -> list[dict]:
    """Per (scenario, config) group: compared rows by |worst band delta| descending, then the
    silent rows by native peak. `rank` restarts at 1 in each group."""

    def key(r: dict) -> tuple:
        g = GROUP_ORDER.get((r["scenario"], r["config"]), 9)
        cmp_ = r["status"] == "compared"
        gap = -abs(r["worst_band_delta_db"]) if cmp_ else 0.0
        return (g, not cmp_, r["status"], gap, -(r["native_peak_dbfs"] or -999))

    out = sorted(rows, key=key)
    seen: dict[tuple, int] = {}
    for r in out:
        g = (r["scenario"], r["config"])
        seen[g] = seen.get(g, 0) + 1
        r["rank"] = seen[g]
    return out


def round_row(r: dict) -> dict:
    return {k: (round(v, 1) if isinstance(v, float) else v) for k, v in r.items()}


def decoded_fx(ns4py: Path, pfile: Path, engines: str) -> list[str]:
    cp = subprocess.run(
        [sys.executable, str(ns4py), str(pfile), "--decode"],
        capture_output=True,
        text=True,
        check=True,
    )
    return fx_enabled(json.loads(cp.stdout)["decoded"], engines)


def filter_programs(progs: list[dict], args: argparse.Namespace) -> list[dict]:
    """Keeps the programs `--only-csv` lists under `--only-primary` (all when not given)."""
    if not args.only_csv:
        return progs
    keep = only_entries(args.only_csv, args.only_primary)
    return [p for p in progs if p["entry"] in keep]


def collect(args: argparse.Namespace) -> int:
    rows = []
    here = Path(__file__).parent
    for prog in filter_programs(read_programs(args.csv), args):
        pfile = args.work / "progs" / f"{slug(prog['entry'])}.ns4p"
        if not pfile.exists():
            continue
        fx = decoded_fx(here / "ns4_inspect.py", pfile, prog["engines"])
        for scenario, tag in plan(prog["engines"], args.tap, args.tap_only):
            r = row_numbers(args.work, prog, scenario, tag)
            if r is None:
                continue
            r["fx_on"] = "+".join(fx) if fx else "off"
            r["status"] = status_of(r)
            rows.append(r)
    rows = rank_rows(rows)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=COLUMNS, extrasaction="ignore")
        w.writeheader()
        w.writerows(round_row(r) for r in rows)
    print(f"{args.out}: {len(rows)} rows")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--images", type=Path, required=True)
    r.add_argument("--backup", required=True)
    r.add_argument("--bin", type=Path, required=True)
    r.add_argument("--sample", type=Path, help="stand-in sample file for sy-key")
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument("--limit", type=int, help="first N programs (smoke test)")
    for p in (r, sub.add_parser("collect")):
        p.add_argument("--work", type=Path, required=True)
        p.add_argument(
            "--csv", type=Path, required=True, help="program-ranking.csv (entry, engines)"
        )
        p.add_argument(
            "--tap", action="store_true", help="add the synth-tap job (NS4_LLE_SYNTH_TAP)"
        )
        p.add_argument("--tap-only", action="store_true", help="only the synth-tap job")
        p.add_argument("--only-csv", type=Path, help="lle-silent-causes.csv to filter by")
        p.add_argument("--only-primary", default="synth_tap", help="`primary` value to keep")
    sub.choices["collect"].add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    if ns.cmd == "collect":
        return collect(ns)
    progs = filter_programs(read_programs(ns.csv), ns)[: ns.limit]
    with ThreadPoolExecutor(ns.jobs) as ex:
        list(ex.map(lambda p: run_program(ns, p), progs))
    return 0


if __name__ == "__main__":
    sys.exit(main())
