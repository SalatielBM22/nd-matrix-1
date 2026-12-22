#!/usr/bin/env python3
"""Layer level and velocity response of the LLE lane, the LLE host and the native render.

The `smp` census (`lle_smp_census.py`) compares the native render with a lane tap that sits before
the FX core, so a level gap there mixes the tap with the native gain. This sweep plays each piano
and sample-A program with one layer isolated (every other layer at level 0) at several layer levels
and velocities, and records the held-window RMS of the LLE lane, the LLE host and the native render.
Slopes do not depend on a constant offset of a unity stand-in (`lle_layer_slopes_report.py`).

    python tools/lle_layer_slopes.py run --work W --images target/golden --backup BK.ns4b \
        --bin target/release --sample target/golden/arm/sample.nsmp4 \
        --causes docs/research/data/lle-silent-causes.csv --only piano,scenario --jobs 4

Variants per program (`variants`): `stored` (the program as shipped), `L90`/`L64`/`L40` and `L127`
(isolated layer at that level, velocity 100), `V40`/`V70`/`V127` (level 127), `fxoff` (level 127,
the layer's FX block off). Sample programs also render natively with the stand-in sample's id
(`native_si`), so the LLE's stand-in sample does not enter their gap. `.npno` files are cached under
`W/npno`; WAVs are deleted once measured; the JSON per program holds numbers only (D20, D128).
Provenance: EMPIRICAL (one deterministic run per variant).
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import arm_piano_bind
import compare_core_lle as cc
import lle_census_routing as routing
import lle_level_patch as patch
import lle_parity_census as c
import lle_program_census as census
import make_program_eeprom as mpe
import ns4_inspect
from wav_stats import read_wav

LEVELS = (127, 90, 64, 40)
VELOCITIES = (40, 70, 100, 127)
CHIP = {"smp-key": "smp", "sy-key": "sy"}


def active_layer(data: bytes, scenario: str, piano_b_only: bool) -> str:
    """The layer the sweep moves: piano A, else synth A. A program with only piano B is rejected:
    `smp-key` binds the sound to layer A and taps layer A."""
    if scenario == "smp-key":
        if piano_b_only:
            raise RuntimeError("only piano B is enabled: smp-key binds and taps layer A")
        return "piano_a"
    return "synth_a"


def variants(data: bytes, layer: str) -> dict[str, tuple[bytes, int]]:
    """`{name: (program bytes, velocity)}` of the sweep for the isolated `layer`."""
    full = patch.isolate(data, layer, 127)
    out: dict[str, tuple[bytes, int]] = {"stored": (data, 100)}
    for level in LEVELS:
        out[f"L{level}"] = (patch.isolate(data, layer, level), 100)
    for v in VELOCITIES:
        if v != 100:
            out[f"V{v}"] = (full, v)
    out["fxoff"] = (patch.fx_off(full, layer), 100)
    return out


def held_pair(native: Path, lle: Path, ticks: int) -> tuple[float | None, float | None]:
    """Held-window RMS (dBFS) of the native and the LLE file, the census window of both."""
    on, off = c.note_times_s(ticks)
    a, ra = read_wav(native.read_bytes())
    b, rb = read_wav(lle.read_bytes())
    rep = cc.compare(
        cc.to_mono(a),
        cc.to_mono(b),
        lle_rate=float(rb),
        core_rate=int(ra),
        lle_on=on,
        core_off=min(0.25, off - on),
        lle_off=off,
    )
    held = rep.get("held")
    if not held:
        return None, None
    return held["core_rms_db"], held["lle_rms_db"]


def native_render(args: argparse.Namespace, prog: Path, vel: int, ticks: int, out: Path) -> str:
    cmd = [
        str(args.bin / "ns4"),
        "render-patch",
        str(prog),
        "--backup",
        args.backup,
        "--program-file",
        str(prog),
        "--note",
        "60",
        "--velocity",
        str(vel),
        "--frames",
        "24000",
        "--hold",
        str(c.native_hold_frames(ticks)),
        "--wav",
        str(out),
    ]
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def golden_run(args: argparse.Namespace, world: Path, scenario: str, vel: int, out: Path) -> None:
    ticks = routing.ticks_for(scenario)
    cmd = c.golden_command(str(args.bin / "lle_golden"), world, scenario, ticks, out)
    cp = subprocess.run([*cmd, "--velocity", str(vel)], check=False, capture_output=True, text=True)
    if cp.returncode:
        raise RuntimeError(f"lle_golden exit {cp.returncode}: {cp.stderr[-400:]}")


def extract(args: argparse.Namespace, member: str, out: Path) -> None:
    subprocess.run(
        [str(args.bin / "ns4"), "backup", args.backup, "--extract", member, str(out)],
        check=True,
        stdout=subprocess.DEVNULL,
    )


def piano_file(args: argparse.Namespace, member: str) -> Path:
    cache = args.work / "npno"
    cache.mkdir(parents=True, exist_ok=True)
    out = cache / Path(member).name
    if not out.exists():
        # one directory per caller: two workers may want the same piano at once
        with tempfile.TemporaryDirectory(dir=cache) as d:
            tmp = Path(d) / out.name
            extract(args, member, tmp)
            tmp.replace(out)
    return out


def scenarios(causes: Path, only: str) -> dict[str, str]:
    """`{entry: scenario}`: the D395 routing by the cause table's `primary`."""
    keep = set(only.split(","))
    with causes.open(encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))
    by = {"piano": "smp-key", "scenario": "sy-key"}
    return {r["entry"]: by[r["primary"]] for r in rows if r["primary"] in keep}


def standin_sample_id() -> int:
    """Sample id of the stand-in `.nsmp4`: the firmware name hash of its file stem."""
    return arm_piano_bind.nord_name_hash(Path(census.STAND_IN_SAMPLE).stem)


def parse_peek(log: str) -> int:
    """The byte of an `arm-peek ... = ADDR: WORD` line of `lle_engine_run`."""
    m = re.search(r"arm-peek \S+ = 0x[0-9a-f]+: ([0-9a-f]{8})", log)
    if not m:
        raise RuntimeError("no arm-peek line")
    return int(m.group(1), 16) & 0xFF


def reverb_global(args: argparse.Namespace, world: Path) -> int:
    """The firmware's layer 0 Reverb GLOBAL byte `[mixer + 0x5B8]`, mixer = `[0xC055D720]` (OS
    v1.66, `piano-layer-law-chain.md` s1) after booting the world's program."""
    (world / "arm" / "eeprom.bin").write_bytes((world / "arm" / "eeprom-piano.bin").read_bytes())
    cp = subprocess.run(
        [
            str(args.bin / "lle_engine_run"),
            "--dir",
            str(world),
            "--ticks",
            "300",
            "--runs",
            "1",
            "--keep-boot-ports",
            "--arm-peek",
            "0xC055D720>0x5B8:1",
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    return parse_peek(cp.stdout + cp.stderr)


def check_standin(args: argparse.Namespace) -> None:
    """`native_si` renders `census.STAND_IN_SAMPLE` by name, so `--sample` must be that file."""
    with tempfile.TemporaryDirectory(dir=args.work) as d:
        want = Path(d) / "standin.nsmp4"
        extract(args, census.STAND_IN_SAMPLE, want)
        if want.read_bytes() != args.sample.read_bytes():
            raise RuntimeError(f"--sample is not the stand-in {census.STAND_IN_SAMPLE}")


def program_fields(data: bytes, layer: str, member: str | None) -> dict:
    """The sound and the program fields of a piano `layer` (empty for a sample layer)."""
    if not layer.startswith("piano"):
        return {}
    return {
        "piano_file": Path(member).stem if member else None,
        **{k: patch.piano_field(data, layer, k) for k in ("dyn_comp", "unison", "touch")},
    }


def layer_member(log: str, layer: str) -> str | None:
    """The `.npno` backup entry `ns4 render-patch` resolved for `layer`."""
    if layer == "piano_b":
        m = re.search(r'piano_b:\s*Some\("([^"]+)"\)', log)
        return m.group(1) if m else None
    return routing.piano_member(log)


def flags(args: argparse.Namespace, entry: str) -> None:
    """Adds `reverb_global` and the piano fields to an already measured program."""
    result = args.work / f"{census.slug(entry)}.json"
    rec = json.loads(result.read_text())
    work = c.fresh_dir(args.work / "run" / census.slug(entry))
    extract(args, entry, work / "program.ns4p")
    world = work / "world"
    census.setup_world(world, args.images, args.base_eeprom, args.sample)
    image = mpe.make_image(args.base_eeprom, (work / "program.ns4p").read_bytes(), "flags")
    (world / "arm" / "eeprom-piano.bin").write_bytes(image)
    rec["reverb_global"] = reverb_global(args, world)
    log = native_render(args, work / "program.ns4p", 100, 6000, work / "probe.wav")
    data = (work / "program.ns4p").read_bytes()
    rec.update(program_fields(data, rec["layer"], layer_member(log, rec["layer"])))
    result.write_text(json.dumps(rec))


def measure(args: argparse.Namespace, entry: str, scenario: str, standin: int) -> None:
    sid = census.slug(entry)
    result = args.work / f"{sid}.json"
    if result.exists():
        if json.loads(result.read_text())["layer"] == "piano_b":
            result.unlink()
            raise RuntimeError("saved piano B result removed: smp-key binds and taps layer A")
        return
    work = c.fresh_dir(args.work / "run" / sid)
    pfile = work / "program.ns4p"
    extract(args, entry, pfile)
    data = pfile.read_bytes()
    log = native_render(args, pfile, 100, 6000, work / "probe.wav")
    decoded = ns4_inspect.decode_cbin_payload("ns4p", data[patch.HEADER :])
    enabled = {k: bool(decoded["piano"][k]["enabled"]) for k in ("layer_a", "layer_b")}
    b_only = enabled["layer_b"] and not enabled["layer_a"]
    layer = active_layer(data, scenario, b_only)
    ticks = routing.ticks_for(scenario)
    world = work / "world"
    census.setup_world(world, args.images, args.base_eeprom, args.sample)
    if scenario == "smp-key":
        member = layer_member(log, layer)
        if member is None:
            raise RuntimeError(f"{entry}: no .npno resolved")
        link = world / "arm" / "piano.npno"
        link.symlink_to(piano_file(args, member).resolve())
    row: dict = {
        "entry": entry,
        "scenario": scenario,
        "layer": layer,
        "level_a": patch.level_of(data, layer[:-1] + "a"),
        "level_b": patch.level_of(data, layer[:-1] + "b"),
        "enabled_b": enabled["layer_b"],
        "fx": {
            k: v["enabled"]
            for k, v in decoded["piano" if scenario == "smp-key" else "synth"][
                "fx_" + layer[-1]
            ].items()
            if isinstance(v, dict) and "enabled" in v
        },
        "variants": {},
        **program_fields(data, layer, layer_member(log, layer)),
    }
    for name, (prog_bytes, vel) in variants(data, layer).items():
        vfile = work / f"{name}.ns4p"
        vfile.write_bytes(prog_bytes)
        image = mpe.make_image(args.base_eeprom, prog_bytes, "sweep")
        for eeprom in ("eeprom-organ.bin", "eeprom-sample.bin", "eeprom-piano.bin"):
            (world / "arm" / eeprom).write_bytes(image)
        nat = work / f"{name}.wav"
        native_render(args, vfile, vel, ticks, nat)
        wav = c.fresh_dir(work / f"wav_{name}")
        golden_run(args, world, scenario, vel, wav)
        out: dict = {}
        for side, path in (
            ("lane", wav / f"{scenario}_{ticks}_{CHIP[scenario]}.wav"),
            ("host", wav / f"{scenario}_{ticks}.wav"),
        ):
            if path.exists():
                native_db, out[side] = held_pair(nat, path, ticks)
                if native_db is not None:
                    out["native"] = native_db
        if scenario == "sy-key":
            si = work / f"{name}_si.ns4p"
            si.write_bytes(patch.with_sample_id(prog_bytes, standin))
            nat_si = work / f"{name}_si.wav"
            native_render(args, si, vel, ticks, nat_si)
            lane = wav / f"{scenario}_{ticks}_{CHIP[scenario]}.wav"
            if lane.exists():
                out["native_si"] = held_pair(nat_si, lane, ticks)[0]
        if name == "stored":
            row["reverb_global"] = reverb_global(args, world)
        row["variants"][name] = out
        for f in work.glob("*.wav"):
            f.unlink()
        c.fresh_dir(wav).rmdir()
    result.write_text(json.dumps(row))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", help="measure (or, with --flags-only, annotate) the programs")
    r.add_argument("--flags-only", action="store_true", help="annotate measured JSON")
    r.add_argument("--work", type=Path, required=True)
    r.add_argument("--images", type=Path, required=True)
    r.add_argument("--backup", required=True)
    r.add_argument("--bin", type=Path, required=True)
    r.add_argument("--sample", type=Path, required=True, help="stand-in sample for sy-key")
    r.add_argument("--causes", type=Path, required=True, help="lle-silent-causes.csv")
    r.add_argument("--only", default="piano,scenario")
    r.add_argument("--jobs", type=int, default=2)
    r.add_argument("--limit", type=int)
    ns = ap.parse_args(argv)
    ns.work.mkdir(parents=True, exist_ok=True)
    ns.base_eeprom = (ns.images / "arm" / "eeprom.bin").read_bytes()
    entries = list(scenarios(ns.causes, ns.only).items())[: ns.limit]
    standin = standin_sample_id()
    if not ns.flags_only and any(scenario == "sy-key" for _, scenario in entries):
        check_standin(ns)
    failed: list[str] = []

    def one(item: tuple[str, str]) -> None:
        entry = item[0]
        try:
            if ns.flags_only:
                flags(ns, entry)
            else:
                measure(ns, *item, standin)
        except (RuntimeError, OSError, subprocess.CalledProcessError) as e:
            failed.append(f"{entry}: {e}")

    with ThreadPoolExecutor(ns.jobs) as ex:
        list(ex.map(one, entries))
    for line in failed:
        print(line, file=sys.stderr)
    print(f"{len(entries) - len(failed)} of {len(entries)} programs measured")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
