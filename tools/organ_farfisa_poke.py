"""Lane-side test of the Farfisa register words: poke reference values into the LLE lane.

D396 / `docs/research/organ-farfisa-register-words.md`. The Farfisa lane level follows the register
(drawbars and tabs) through ARM words posted once to PNO core 1 `DM`, before the key. This tool
runs the LLE lane (`lle_golden --scenario pno-key`, Leslie-chain install as in
`organ_level_census.py`) with `NS4_LLE_DM_POKE` writing the *reference* program's values of one word
set into every program, and compares the lane with the native `chain` level of the committed grid
(`docs/research/data/organ-level-farfisa-grid.json`).

`run` writes one JSON line per (set, program, note); `report` joins them with the grid. The word
values of `REF` are the last values the ARM posted for the all-stops variant (`ns4 store-program
... --drawbars 8,8,8,8,8,8,8,8,8` of Farfisa II) in `*_pno1_posts.txt`; they are note independent
(checked at notes 48, 60, 72). EMPIRICAL: read from a local lane run, not from the firmware image.
"""

import argparse
import json
import os
import queue
import statistics
import subprocess
import sys
import threading
from pathlib import Path

from organ_level_census import DAC_OFFSET_DB, SWELL_BOOT_DB, held_rms_db, lle_env

# EMPIRICAL: ARM-posted words of Farfisa II, drawbars 888888888 (lane run posts, pass 291).
REF: dict[int, str] = {
    0xC2C2C: "3F800000", 0xC2C36: "3F7F358C", 0xC2C38: "3F7E6B18", 0xC2C3C: "3EC6F978",
    0xC2CC8: "3DF00000", 0xC2CC9: "3D780020", 0xC2CCE: "3F400000", 0xC2CCF: "3F400000",
    0xC2CD0: "3F400000", 0xC2CD1: "3F400000", 0xC2CD2: "3F400000", 0xC2CD3: "3F400000",
    0xC2D5A: "3E800000", 0xC2D5B: "3E800000", 0xC2D5C: "00000000", 0xC2D5D: "00000000",
    0xC2D5E: "3E800000", 0xC2D76: "3F1A36E2", 0xC2D77: "3E390968", 0xC2D78: "3E018930",
    0xC2D79: "3DB923A0",
}  # fmt: skip
RANGES = {
    "BLK": (0xC2C2C, 0xC2C3C),
    "TAB": (0xC2CC8, 0xC2CD3),
    "C5A": (0xC2D5A, 0xC2D5E),
    "D76": (0xC2D76, 0xC2D79),
}
SETS: dict[str, list[int]] = {"E0": []}
for _name, (_lo, _hi) in RANGES.items():
    SETS[_name] = [a for a in REF if _lo <= a <= _hi]
SETS["REST"] = SETS["TAB"] + SETS["C5A"] + SETS["D76"]
SETS["ALL"] = SETS["BLK"] + SETS["REST"]
POKE_TICKS = (400, 800, 1200)  # after the ARM posts (tick 322), before the key (tick 1500)
NOTES = (48, 60, 72)


def pokes(addrs: list[int], ticks: tuple[int, ...] = POKE_TICKS) -> str:
    """`NS4_LLE_DM_POKE` text writing `REF` of `addrs` to `pno1` before each tick."""
    return ",".join(f"pno1:{a:X}:{REF[a]}:{t}" for t in ticks for a in addrs)


def entry_key(entry: str) -> str:
    """Program name without folder, extension and spaces (`Farfisa II.ns4p` -> `FarfisaII`)."""
    return entry.rsplit("/", 1)[-1].removesuffix(".ns4p").replace(" ", "")


def programs(root: Path) -> dict[str, Path]:
    """The ten sounding Farfisa programs: two factory ones and eight drawbar variants."""
    out = {
        "FarfisaII": root / "programs/Program/Bank C/Farfisa II.ns4p",
        "TinyTransistor": root / "programs/Program/Bank A/Tiny Transistor.ns4p",
    }
    for base in ("FarfisaII", "TinyTransistor"):
        for d in ("800000000", "000800000", "000000008", "888888888"):
            out[f"{base}_db{d}"] = root / f"programs_var/Variants/{base}_db{d}.ns4p"
    return out


def run_cell(a: argparse.Namespace, wid: int, name: str, prog: Path, note: int, s: str) -> dict:
    """One lane run (own `--lle-dir` copy `w<wid>`); returns the row."""
    lle_dir = a.lle_dir_prefix.with_name(f"{a.lle_dir_prefix.name}{wid}")
    out = a.work / f"w{wid}" / f"{s}_{name}_{note}"
    out.mkdir(parents=True, exist_ok=True)
    for f in out.glob("*"):
        f.unlink()
    tools = Path(__file__).parent
    eep = lle_dir / "arm"
    cmd = [sys.executable, str(tools / "make_program_eeprom.py"), str(eep / "eeprom.bin")]
    subprocess.run(
        [*cmd, str(prog), str(eep / "eeprom-organ.bin")], check=True, capture_output=True
    )
    env = dict(os.environ, **lle_env(False))
    if SETS[s]:
        env["NS4_LLE_DM_POKE"] = pokes(SETS[s])
    key = [] if note == 60 else ["--notes", str(note), "--velocity", "100"]
    # exits 1 without a golden pin; the WAVs are the result
    subprocess.run(
        [str(a.lle), "--dir", str(lle_dir), "--scenario", "pno-key", "--ticks", "12000",
         "--wav", str(out), *key],
        env=env, capture_output=True, check=False,
    )  # fmt: skip
    lane, host = next(out.glob("*_pno1.wav"), None), next(out.glob("*_fx1.wav"), None)
    return {
        "set": s, "prog": name, "note": note,
        "lane": held_rms_db(lane.read_bytes()) if lane else None,
        "host_dac": held_rms_db(host.read_bytes()) + DAC_OFFSET_DB if host else None,
    }  # fmt: skip


def run(a: argparse.Namespace) -> None:
    """Runs the grid on `a.workers` threads, appending rows to `a.out`."""
    progs = programs(a.reference)
    jobs: queue.Queue = queue.Queue()
    for s in a.sets or SETS:
        for name, prog in progs.items():
            for note in NOTES:
                jobs.put((s, name, prog, note))
    lock = threading.Lock()

    def worker(wid: int) -> None:
        while True:
            try:
                s, name, prog, note = jobs.get_nowait()
            except queue.Empty:
                return
            row = run_cell(a, wid, name, prog, note, s)
            with lock, a.out.open("a") as f:
                f.write(json.dumps(row) + "\n")

    ts = [threading.Thread(target=worker, args=(w,)) for w in range(1, a.workers + 1)]
    [t.start() for t in ts]
    [t.join() for t in ts]


def native_by_cell(grid_rows: list[dict]) -> dict[tuple[str, int], float]:
    """Native `chain` (organ FX off) of the grid at velocity 100, by (program key, note)."""
    return {
        (entry_key(r["entry"]), r["note"]): r["chain_nofx"]
        for r in grid_rows
        if r["velocity"] == 100 and r.get("chain_nofx") is not None
    }


def reference_cell(prog: str, note: int) -> tuple[str, int]:
    """All-stops variant of the same family (`FarfisaII_db000800000` -> `FarfisaII_db888888888`)."""
    return prog.split("_")[0] + "_db888888888", note


def report(rows: list[dict], native: dict[tuple[str, int], float]) -> dict[str, dict]:
    """Per set: delta (native - host DAC - swell) range and sd, mean lane move, share of ALL.

    `family_dev_*` is the lane distance (dB) of each drawbar variant from the all-stops variant of
    its family: 0 means the poked words carry the whole register dependence of the lane.
    """
    by: dict[str, dict] = {}
    for r in rows:
        if r["host_dac"] is not None:
            by.setdefault(r["set"], {})[(r["prog"], r["note"])] = r["host_dac"]
    base, full = by.get("E0", {}), by.get("ALL", {})
    out: dict[str, dict] = {}
    for s, cells in by.items():
        d = [native[k] - v - SWELL_BOOT_DB for k, v in cells.items() if k in native]
        move = [abs(v - base[k]) for k, v in cells.items() if k in base]
        share = [
            (v - base[k]) / (full[k] - base[k])
            for k, v in cells.items()
            if k in base and k in full and abs(full[k] - base[k]) >= 3.0
        ]
        dev = [
            abs(v - cells[reference_cell(*k)])
            for k, v in cells.items()
            if "_db" in k[0] and reference_cell(*k) in cells
        ]
        out[s] = {
            "n": len(d), "delta_min": min(d, default=None), "delta_max": max(d, default=None),
            "delta_mean": statistics.fmean(d) if d else None,
            "delta_sd": statistics.pstdev(d) if d else None,
            "lane_move_mean": statistics.fmean(move) if move else None,
            "share_of_all_mean": statistics.fmean(share) if share else None,
            "share_cells": len(share),
            "family_dev_max": max(dev) if dev else None,
            "family_dev_mean": statistics.fmean(dev) if dev else None,
        }  # fmt: skip
    return out


def main(argv: list[str] | None = None) -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", help="run the lane grid (hours: 10 programs x 3 notes x sets)")
    r.add_argument("--lle", type=Path, required=True, help="lle_golden binary")
    r.add_argument("--lle-dir-prefix", type=Path, required=True, help="DIR prefix, DIR1..DIRn")
    r.add_argument("--reference", type=Path, required=True, help=".reference directory")
    r.add_argument("--work", type=Path, required=True)
    r.add_argument("--out", type=Path, required=True, help="JSON-lines file, appended")
    r.add_argument("--workers", type=int, default=6)
    r.add_argument("sets", nargs="*", help=f"any of {', '.join(SETS)} (default all)")
    p = sub.add_parser("pokes", help="print the NS4_LLE_DM_POKE text of a set")
    p.add_argument("set", choices=list(SETS))
    q = sub.add_parser("report", help="join rows with the grid and print the per-set summary")
    q.add_argument("rows", type=Path)
    q.add_argument("--grid", type=Path, required=True)
    a = ap.parse_args(argv)
    if a.cmd == "run":
        run(a)
    elif a.cmd == "pokes":
        print(pokes(SETS[a.set]))
    else:
        rows = [json.loads(line) for line in a.rows.read_text().splitlines() if line]
        grid = json.loads(a.grid.read_text())["rows"]
        print(json.dumps(report(rows, native_by_cell(grid)), indent=1))


if __name__ == "__main__":
    main()
