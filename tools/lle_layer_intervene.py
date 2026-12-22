#!/usr/bin/env python3
"""Change one field of one piano program and measure lane, host and native again.

Co-variation across programs does not explain a gap. This changes the suspected cause inside one
program (`dyn_comp`, `unison`, `touch` as the positive control, or the sound, by the name hash of
another `.npno`) and reports the velocity slopes, the level residual and the levels at velocity 100.

    python tools/lle_layer_intervene.py --work W --images target/golden --backup BK.ns4b \
        --bin target/release --program "Program/Bank A/Felt Clouds.ns4p" \
        --dyn-comp 0 --dyn-comp 2
    python tools/lle_layer_intervene.py ... --program P --sound "Piano/.../EGrand 3 Sml 6.1.npno"

Every run isolates piano A (FX off, so only the sound and the field differ). Numbers only (D20,
D128). Provenance: EMPIRICAL (one deterministic run per row).
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

import arm_piano_bind
import lle_census_routing as routing
import lle_layer_slopes as s
import lle_layer_slopes_report as report
import lle_level_patch as patch
import lle_parity_census as c
import lle_program_census as census
import make_program_eeprom as mpe
import numpy as np
from wav_stats import read_wav

LAYER = "piano_a"


def edits(data: bytes, args: argparse.Namespace) -> list[tuple[str, bytes, str | None]]:
    """`(label, program bytes, sound member or None for the program's own)` per requested row."""
    base = patch.fx_off(patch.isolate(data, LAYER, 127), LAYER)
    rows: list[tuple[str, bytes, str | None]] = [("own", base, None)]
    for v in args.dyn_comp or []:
        rows.append((f"dyn_comp={v}", patch.with_piano_field(base, LAYER, "dyn_comp", v), None))
    for v in args.touch or []:
        rows.append((f"touch={v}", patch.with_piano_field(base, LAYER, "touch", v), None))
    for v in args.unison or []:
        rows.append((f"unison={v}", patch.with_piano_field(base, LAYER, "unison", v), None))
    for member in args.sound or []:
        h = arm_piano_bind.nord_name_hash(Path(member).stem)
        rows.append(
            (Path(member).stem, patch.with_piano_field(base, LAYER, "name_hash", h), member)
        )
    return rows


def stereo(path: Path, start_s: float, end_s: float) -> tuple[float, float, float]:
    """RMS (dBFS) of the left and the right channel and their correlation in `[start_s, end_s)`.
    The census window compares a mono mix, which loses level when the channels are out of phase."""
    a, rate = read_wav(path.read_bytes())
    w = a[int(start_s * rate) : int(end_s * rate)]
    db = [float(10 * np.log10(np.mean(w[:, ch] ** 2) + 1e-24)) for ch in (0, 1)]
    return db[0], db[1], float(np.corrcoef(w[:, 0], w[:, 1])[0, 1])


def run_row(args: argparse.Namespace, data: bytes, member: str | None) -> dict:
    """Velocity variants of `data`; the sound bound to the LLE is `member`, else the program's."""
    work = c.fresh_dir(args.work / "intervene")
    pfile = work / "program.ns4p"
    pfile.write_bytes(data)
    ticks = routing.ticks_for("smp-key")
    log = s.native_render(args, pfile, 100, ticks, work / "n.wav")
    member = member or routing.piano_member(log)
    native_member = routing.piano_member(log)
    if not native_member or not re.search(re.escape(Path(member).stem), native_member):
        raise RuntimeError(f"native resolved {native_member}, wanted {member}")
    world = work / "world"
    census.setup_world(world, args.images, mpe.make_image(args.base_eeprom, data, "x"), None)
    (world / "arm" / "piano.npno").symlink_to(s.piano_file(args, member).resolve())
    points: dict[str, list[tuple[float, float | None]]] = {"lane": [], "host": [], "native": []}
    resid, at100 = None, {}
    for vel in s.VELOCITIES:
        nat = work / f"n{vel}.wav"
        s.native_render(args, pfile, vel, ticks, nat)
        wav = c.fresh_dir(work / f"w{vel}")
        s.golden_run(args, world, "smp-key", vel, wav)
        lane = s.held_pair(nat, wav / f"smp-key_{ticks}_smp.wav", ticks)
        host = s.held_pair(nat, wav / f"smp-key_{ticks}.wav", ticks)
        points["native"].append((vel, host[0]))
        points["lane"].append((vel, lane[1]))
        points["host"].append((vel, host[1]))
        if vel == 100 and host[0] is not None and host[1] is not None:
            resid = host[0] - host[1] - report.DAC_DB
            at100 = {"native_db": host[0], "lane_db": lane[1], "host_db": host[1]}
            on, off = c.note_times_s(ticks)
            for side, path, span in (
                ("lane", wav / f"smp-key_{ticks}_smp.wav", (on, off)),
                ("native", nat, (0.0, min(0.25, off - on))),
            ):
                at100.update(
                    zip((f"{side}_l_db", f"{side}_r_db", f"{side}_corr"), stereo(path, *span))
                )
    return {
        **{f"{k}_vel_slope": report.slope(v) for k, v in points.items()},
        "resid": resid,
        **at100,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--images", type=Path, required=True)
    ap.add_argument("--backup", required=True)
    ap.add_argument("--bin", type=Path, required=True)
    ap.add_argument("--program", required=True, help="backup entry of a piano program")
    ap.add_argument("--dyn-comp", type=int, action="append", choices=range(4))
    ap.add_argument("--touch", type=int, action="append", choices=(0, 1, 2))
    ap.add_argument("--unison", type=int, action="append", choices=range(4))
    ap.add_argument("--sound", action="append", help="backup entry of another .npno")
    ns = ap.parse_args(argv)
    ns.work.mkdir(parents=True, exist_ok=True)
    ns.base_eeprom = (ns.images / "arm" / "eeprom.bin").read_bytes()
    src = ns.work / "source.ns4p"
    s.extract(ns, ns.program, src)
    print(f"# {ns.program}")
    for label, data, member in edits(src.read_bytes(), ns):
        row = run_row(ns, data, member)
        print(label, " ".join(f"{k}={v:.3f}" for k, v in row.items() if v is not None))
    return 0


if __name__ == "__main__":
    sys.exit(main())
