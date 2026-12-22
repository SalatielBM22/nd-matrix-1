#!/usr/bin/env python3
"""Full-sound census of the native engine against the LLE oracle over the factory programs.

One held note (MIDI 60, velocity 100) per program, the same tick times on both sides, effects on
(`wet`) and every effect off (`dry`). The oracle runs the real ARM and SHARC images through
`lle_engine_run`; the native side is `lle_census_native`. Measurement and ranking are in
`lle_census_metrics.py`, method and results in `docs/research/native-vs-lle-full-sound.md`.

    cargo build --release -p nord-tools --bin lle_census_native --bin lle_engine_run
    uv run python tools/lle_full_census.py run --work W --lle-dir DIR --backup BK.ns4b [--jobs 4]
    uv run python tools/lle_census_metrics.py measure --work W --out docs/research/data/X.csv

`DIR` holds the chip images (`FX/ PNO/ ORG/ SY/ SMP/`) and `arm/{bank0_*,eeprom.bin}` (see the
research note for the commands). Finished runs are skipped, so an interrupted census resumes.
`W` holds vendor-derived programs, sounds, EEPROM images and audio: keep it out of the
repository (D20, D128).

Oracle configuration per program (`oracle_config`, always with `ORACLE_ENV` for the Leslie):

- piano only: the assumed routing with the piano chip read at its layer bus (`--smp-bus-tap`,
  a unity stand-in, so only piano programs are comparable in level among themselves), chips SMP
  and FX.
- anything else: the firmware routing (`--fx-routing firmware`), chips PNO, ORG and FX, plus SY
  for a sample layer. It carries no piano, so a program with a piano and another engine is
  compared against the native render without its piano (`*-np.wav`).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import make_program_eeprom as mpe

NOTE = 60
VELOCITY = 100
NOTE_ON = 1500
NOTE_OFF = 9500
TICKS = 14000
TIMEOUT_S = 900
PIANO_BIND_TICK = 200
#: The oracle boots with the swell pedal at 100 (`lle-amp-stage.md`), the native engine at 127, so
#: organ programs get `CC4 = 127` before the note unless a script moves the pedal itself.
SWELL_TICK = 1200
CHIP_FILES = ("core1_sram.bin", "core2_sram.bin")
#: The SHARC+ FIR accelerator the organ's Leslie runs on (D304, `b3-leslie-fir-accel.md`); a
#: program without rotary renders the same bytes with and without it.
ORACLE_ENV = {"NS4_LLE_FIR_ACCEL": "1"}


def events() -> list[str]:
    """The note of the census in the grammar of `lle_census_native --event`."""
    return [f"{NOTE_ON}:on:{NOTE}:{VELOCITY}", f"{NOTE_OFF}:off:{NOTE}"]


def native_command(
    exe: Path,
    backup: Path,
    work: Path,
    jobs: int,
    only: Path | None,
    script: list[str] | None = None,
) -> list[str]:
    """`script` replaces the census note (`lle_controller_laws.py`)."""
    cmd = [str(exe), str(backup), str(work), "--ticks", str(TICKS), "--jobs", str(jobs)]
    for e in script or events():
        cmd += ["--event", e]
    if only:
        cmd += ["--only-file", str(only)]
    return cmd


def piano_only(row: dict) -> bool:
    return row["engines"] == ["piano"]


def native_variant(row: dict, variant: str) -> str:
    """The native WAV the oracle's `variant` compares with: without the piano when mixed."""
    mixed = "piano" in row["engines"] and not piano_only(row)
    return f"{variant}-np" if mixed else variant


def oracle_chips(row: dict) -> dict[str, tuple[int, ...]]:
    """Chip directory to core numbers the run needs."""
    if piano_only(row):
        return {"SMP": (1,), "FX": (1, 2)}
    chips: dict[str, tuple[int, ...]] = {"PNO": (1, 2), "ORG": (1, 2), "FX": (1, 2)}
    if "sample" in row["engines"] and row.get("sample"):
        chips["SY"] = (1,)
    return chips


def oracle_events(script: list[str]) -> list[str]:
    """`lle_engine_run` options of a script in the `lle_census_native --event` grammar."""
    flags = {"on": "--note-on", "off": "--note-off", "cc": "--cc", "bend": "--bend"}
    args = []
    for event in script:
        tick, kind, values = event.split(":", 2)
        args += [flags[kind], f"{tick}:{values}"]
    return args


def oracle_config(row: dict, variant: str, script: list[str] | None = None) -> list[str]:
    """`lle_engine_run` options of one program and variant, without `--dir` and `--wav`."""
    dry = variant == "dry"
    reverb = row.get("reverb_type")
    args = ["--runs", "1", "--ticks", str(TICKS), "--keep-boot-ports", "--volume", "127"]
    script = script or events()
    args += oracle_events(script)
    if "organ" in row["engines"] and not any(":cc:4:" in e for e in script):
        args += ["--cc", f"{SWELL_TICK}:4:127"]
    args += ["--fx-reverb", "off" if dry or reverb is None else str(reverb)]
    if piano_only(row):
        piano = row.get("piano")
        if piano:
            args += ["--library", piano, "--library-layer", row["piano_layer"]]
            args += ["--library-bind-after", str(PIANO_BIND_TICK), "--npno", piano]
        args.append("--smp-bus-tap")
        return args
    args += ["--fx-routing", "firmware", "--master-clock"]
    if "sample" in row["engines"] and row.get("sample"):
        args += ["--sample", row["sample"]]
    return args


def build_world(world: Path, lle_dir: Path, row: dict, variant: str) -> None:
    """A private image directory: links to the chip images, an EEPROM holding the program."""
    shutil.rmtree(world, ignore_errors=True)
    for chip, cores in oracle_chips(row).items():
        (world / chip).mkdir(parents=True, exist_ok=True)
        for core in cores:
            name = CHIP_FILES[core - 1]
            (world / chip / name).symlink_to((lle_dir / chip / name).resolve())
        l2 = lle_dir / chip / "core1_l2.bin"
        if l2.exists():
            (world / chip / l2.name).symlink_to(l2.resolve())
    (world / "arm").mkdir(parents=True, exist_ok=True)
    for bank in (lle_dir / "arm").glob("bank0_*"):
        (world / "arm" / bank.name).symlink_to(bank.resolve())
    program = Path(row["dry_program" if variant == "dry" else "program"])
    eeprom = (lle_dir / "arm" / "eeprom.bin").read_bytes()
    image = mpe.make_image(eeprom, program.read_bytes(), row["slug"])
    (world / "arm" / "eeprom.bin").write_bytes(image)


def paths(work: Path, slug: str, variant: str) -> tuple[Path, Path]:
    """WAV and status file of one oracle run."""
    base = work / "lle" / f"{slug}.{variant}"
    return base.with_name(base.name + ".wav"), base.with_name(base.name + ".json")


def done(work: Path, slug: str, variant: str) -> bool:
    wav, status = paths(work, slug, variant)
    if not (wav.exists() and status.exists()):
        return False
    return json.loads(status.read_text()).get("rc") == 0


def run_oracle(
    work: Path,
    lle_dir: Path,
    exe: Path,
    row: dict,
    variant: str,
    tag: str = "",
    script: list[str] | None = None,
    extra: tuple[str, ...] = (),
) -> dict:
    """One oracle render to `paths(work, slug, variant + tag)`; `extra` options go last."""
    wav, status = paths(work, row["slug"], variant + tag)
    wav.parent.mkdir(parents=True, exist_ok=True)
    world = work / "world" / f"{row['slug']}.{variant}{tag}"
    started = time.monotonic()
    try:
        build_world(world, lle_dir, row, variant)
        cmd = [str(exe), "--dir", str(world), "--wav", str(wav)]
        cmd += [*oracle_config(row, variant, script), *extra]
        env = os.environ | ORACLE_ENV
        r = subprocess.run(
            cmd, capture_output=True, text=True, timeout=TIMEOUT_S, check=False, env=env
        )
        rc, tail = r.returncode, (r.stderr or r.stdout)[-600:]
    except (OSError, ValueError, subprocess.TimeoutExpired) as e:
        rc, tail = -1, str(e)[-600:]
    finally:
        shutil.rmtree(world, ignore_errors=True)
    result = {"rc": rc, "seconds": round(time.monotonic() - started, 1)}
    if rc != 0:
        result["error"] = tail
    status.write_text(json.dumps(result))
    return result


def load_index(work: Path) -> list[dict]:
    text = (work / "index.jsonl").read_text()
    return [json.loads(line) for line in text.splitlines() if line.strip()]


def jobs_of(rows: list[dict], work: Path) -> list[tuple[dict, str]]:
    """Pending oracle runs. A program without effects gets no second (dry) run: see
    `lle_census_metrics`, which reads its wet run for both."""
    out = []
    for row in rows:
        if "error" in row:
            continue
        variants = ["wet"] if has_no_effects(row) else ["wet", "dry"]
        out += [(row, v) for v in variants if not done(work, row["slug"], v)]
    return out


def has_no_effects(row: dict) -> bool:
    return row.get("fx") == "" and row.get("master_compressor") == 0


def cmd_run(ns: argparse.Namespace) -> int:
    work = ns.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    if not (work / "index.jsonl").exists():
        cmd = native_command(ns.bin / "lle_census_native", ns.backup, work, ns.jobs, ns.only_file)
        subprocess.run(cmd, check=True)
    pending = jobs_of(load_index(work), work)
    print(f"{len(pending)} oracle runs pending", flush=True)
    exe = (ns.bin / "lle_engine_run").resolve()
    failed = 0
    with ThreadPoolExecutor(ns.jobs) as pool:
        runs = pool.map(lambda j: (j, run_oracle(work, ns.lle_dir, exe, *j)), pending)
        for n, ((row, variant), result) in enumerate(runs, 1):
            failed += result["rc"] != 0
            print(f"{n}/{len(pending)} {row['slug']} {variant} {result}", flush=True)
    print(f"done, {failed} failed")
    return 1 if failed else 0


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    run = sub.add_parser("run", help="render both sides of every factory program")
    run.add_argument("--work", type=Path, required=True)
    run.add_argument("--lle-dir", type=Path, required=True)
    run.add_argument("--backup", type=Path, required=True)
    run.add_argument("--bin", type=Path, default=Path("target/release"))
    run.add_argument("--jobs", type=int, default=4)
    run.add_argument("--only-file", type=Path, help="backup entry names, one per line")
    run.set_defaults(func=cmd_run)
    return ap


def main(argv: list[str] | None = None) -> int:
    ns = parser().parse_args(argv)
    return ns.func(ns)


if __name__ == "__main__":
    sys.exit(main())
