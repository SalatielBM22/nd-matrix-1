"""Synth-tap config and per-job bookkeeping of `lle_program_census.py` (split out, D390).

The `tap` job runs `lle_golden` with the opt-in `NS4_LLE_SYNTH_TAP` (default off). The tap is a
unity-gain stand-in (ASSUMED), so its levels are NOT parity numbers and do not rank programs;
see `docs/research/lle-synth-tap-census.md`. The native-render stamp, the per-job done markers and
the `--only-csv` filter live here too so the census driver stays under the file-size rule.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import subprocess
from pathlib import Path

import lle_parity_census as c

#: Environment of the `tap` config: the opt-in synth voice tap of `lle_golden` (default off).
TAP_ENV = {"NS4_LLE_SYNTH_TAP": "1"}
#: Chip that carries the synth voice records, compared in the `tap` config.
TAP_CHIP = "pno2"
#: Bytes hashed from the head and the tail of each stamped file (cheap content identity).
STAMP_EDGE = 1 << 20


def only_entries(csv_path: Path, primary: str) -> set[str]:
    """Entries of `lle-silent-causes.csv` whose `primary` cause is `primary`."""
    with csv_path.open() as fh:
        return {r["entry"] for r in csv.DictReader(fh) if r["primary"] == primary}


def filter_programs(progs: list[dict], args: argparse.Namespace) -> list[dict]:
    """Keeps the programs `--only-csv` lists under `--only-primary` (all when not given)."""
    if not args.only_csv:
        return progs
    keep = only_entries(args.only_csv, args.only_primary)
    return [p for p in progs if p["entry"] in keep]


def job_done(world: Path, tag: str) -> bool:
    """A job is done by its own marker; the old whole-program `done` covers the three
    original jobs (`plain`, `route`, `sy`), never `tap`."""
    return (world / f"done_{tag}").exists() or (tag != "tap" and (world / "done").exists())


def edge_hash(path: Path) -> str:
    """Hash of the first and last MiB of a file (the whole file when it is smaller)."""
    size = path.stat().st_size
    h = hashlib.sha256()
    with path.open("rb") as fh:
        h.update(fh.read(STAMP_EDGE))
        if size > 2 * STAMP_EDGE:
            fh.seek(size - STAMP_EDGE)
            h.update(fh.read(STAMP_EDGE))
    return h.hexdigest()[:16]


def native_stamp(deps: list[Path]) -> str:
    """Identity of the renderer and the backup a native WAV comes from: path, size, mtime and a
    hash of the first and last MiB, so an older bank with the same name and size differs."""
    parts = []
    for d in deps:
        st = d.stat()
        parts.append(f"{d.resolve()}:{st.st_size}:{st.st_mtime_ns}:{edge_hash(d)}")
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


def tap_cause(row: dict) -> str:
    """Cause text of a `tap` config row (ASSUMED; the tap is a unity-gain stand-in)."""
    if not row["lle_host_audible"] and not row["lle_lane_audible"]:
        return "silent even with the synth tap (arp clock, boot recall or unknown; ns4-y6wg)"
    return "synth tap stand-in, unity gain (ASSUMED): shape only, levels are not parity (ns4-y6wg)"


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


def lane_chip(lane: dict) -> str:
    """Chip the lane is compared at: the scenario's own, or `pno2` for the tap config."""
    return lane.get("chip", c.LANE_CHIP[lane["scenario"]])


GROUP_ORDER = {
    ("pno-key", "plain"): 0,
    ("pno-key", "route"): 1,
    ("sy-key", "sy"): 2,
    ("pno-key", "tap"): 3,
    ("smp-key", "smp"): 4,
}
