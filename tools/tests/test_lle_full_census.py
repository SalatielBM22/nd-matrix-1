"""Unit tests for tools/lle_full_census.py (synthetic images and a fake oracle, no firmware)."""

from __future__ import annotations

import json
import os
from pathlib import Path

import lle_full_census as fc
from test_arm_program_load import blank_image, program


def row(engines: list[str], **extra: object) -> dict:
    base = {"slug": "Bank_A__X", "engines": engines, "fx": "syn1:rvb", "master_compressor": 0.0}
    base.update(reverb_type=3, sample=None, piano=None, piano_layer="A")
    base.update(extra)
    return base


def lle_dir(root: Path) -> Path:
    for chip in ("PNO", "ORG", "FX", "SY", "SMP"):
        (root / chip).mkdir(parents=True)
        for name in (*fc.CHIP_FILES, "core1_l2.bin"):
            (root / chip / name).write_bytes(b"\0")
    (root / "arm").mkdir()
    (root / "arm" / "bank0_CODE.bin").write_bytes(b"\0")
    (root / "arm" / "eeprom.bin").write_bytes(blank_image())
    return root


def test_both_sides_get_the_same_note() -> None:
    cmd = fc.native_command(Path("n"), Path("b"), Path("w"), 2, None)
    assert [cmd[i + 1] for i, a in enumerate(cmd) if a == "--event"] == fc.events()
    args = fc.oracle_config(row(["synth"]), "wet")
    assert args[args.index("--note-on") + 1] == f"{fc.NOTE_ON}:{fc.NOTE}:{fc.VELOCITY}"
    assert args[args.index("--note-off") + 1] == f"{fc.NOTE_OFF}:{fc.NOTE}"
    assert "--only-file" in fc.native_command(Path("n"), Path("b"), Path("w"), 2, Path("f"))


def test_a_piano_only_program_uses_the_smp_tap_and_no_firmware_routing() -> None:
    r = row(["piano"], piano="p.npno", piano_layer="B")
    args = fc.oracle_config(r, "wet")
    assert "--smp-bus-tap" in args and "--fx-routing" not in args
    assert args[args.index("--library-layer") + 1] == "B"
    assert args[args.index("--npno") + 1] == "p.npno"
    assert fc.oracle_chips(r) == {"SMP": (1,), "FX": (1, 2)}
    assert fc.native_variant(r, "wet") == "wet"


def test_a_mixed_program_runs_without_its_piano_on_both_sides() -> None:
    r = row(["piano", "synth", "sample"], piano="p.npno", sample="s.nsmp4")
    args = fc.oracle_config(r, "wet")
    assert "--library" not in args and args[args.index("--fx-routing") + 1] == "firmware"
    assert args[args.index("--sample") + 1] == "s.nsmp4"
    assert "SY" in fc.oracle_chips(r)
    assert fc.native_variant(r, "dry") == "dry-np"
    assert "SY" not in fc.oracle_chips(row(["organ"]))


def test_the_dry_run_and_a_program_without_reverb_leave_the_reverb_off() -> None:
    wet = fc.oracle_config(row(["synth"]), "wet")
    assert wet[wet.index("--fx-reverb") + 1] == "3"
    for args in (
        fc.oracle_config(row(["synth"]), "dry"),
        fc.oracle_config(row(["synth"], reverb_type=None), "wet"),
    ):
        assert args[args.index("--fx-reverb") + 1] == "off"


def test_build_world_links_the_chips_and_stores_the_variant_program(tmp_path) -> None:
    images = lle_dir(tmp_path / "lle")
    (tmp_path / "p.ns4p").write_bytes(program(0b010, 0, 0b10))
    r = row(["organ"], program=str(tmp_path / "p.ns4p"), dry_program=str(tmp_path / "p.ns4p"))
    world = tmp_path / "world"
    fc.build_world(world, images, r, "dry")
    assert sorted(p.name for p in world.iterdir()) == ["FX", "ORG", "PNO", "arm"]
    assert (world / "FX" / "core1_l2.bin").is_symlink()
    assert (world / "arm" / "bank0_CODE.bin").is_symlink()
    assert (world / "arm" / "eeprom.bin").read_bytes() != blank_image()


def test_a_run_is_recorded_and_skipped_the_next_time(tmp_path) -> None:
    images = lle_dir(tmp_path / "lle")
    (tmp_path / "p.ns4p").write_bytes(program(0b010, 0, 0b10))
    r = row(["synth"], program=str(tmp_path / "p.ns4p"), dry_program=str(tmp_path / "p.ns4p"))
    exe = tmp_path / "oracle.sh"
    exe.write_text('#!/bin/sh\nwhile [ $# -gt 1 ]; do [ "$1" = --wav ] && : > "$2"; shift; done\n')
    os.chmod(exe, 0o755)
    work = tmp_path / "work"
    assert fc.jobs_of([r, {"error": "x"}], work) == [(r, "wet"), (r, "dry")]
    assert fc.run_oracle(work, images, exe, r, "wet")["rc"] == 0
    assert fc.done(work, r["slug"], "wet")
    assert fc.jobs_of([r], work) == [(r, "dry")]
    assert not (work / "world" / "Bank_A__X.wet").exists()


def test_a_failed_run_keeps_its_message_and_is_retried(tmp_path) -> None:
    r = row(["synth"], program="missing", dry_program="missing")
    result = fc.run_oracle(tmp_path, lle_dir(tmp_path / "lle"), Path("no-such-exe"), r, "wet")
    assert result["rc"] == -1 and result["error"]
    assert not fc.done(tmp_path, r["slug"], "wet")


def test_a_program_without_effects_runs_once(tmp_path) -> None:
    r = row(["synth"], fx="")
    assert fc.has_no_effects(r)
    assert fc.jobs_of([r], tmp_path) == [(r, "wet")]
    assert not fc.has_no_effects(row(["synth"], fx="", master_compressor=2.0))


def test_cli_and_index(tmp_path) -> None:
    (tmp_path / "index.jsonl").write_text(json.dumps({"slug": "a"}) + "\n\n")
    assert fc.load_index(tmp_path) == [{"slug": "a"}]
    ns = fc.parser().parse_args(["run", "--work", "w", "--lle-dir", "l", "--backup", "b"])
    assert ns.jobs == 4 and ns.func is fc.cmd_run


def test_the_oracle_runs_with_the_leslie_accelerator(tmp_path) -> None:
    images = lle_dir(tmp_path / "lle")
    (tmp_path / "p.ns4p").write_bytes(program(0b010, 0, 0b10))
    r = row(["organ"], program=str(tmp_path / "p.ns4p"), dry_program=str(tmp_path / "p.ns4p"))
    exe = tmp_path / "oracle.sh"
    exe.write_text('#!/bin/sh\necho "$NS4_LLE_FIR_ACCEL" >&2\nexit 3\n')
    os.chmod(exe, 0o755)
    result = fc.run_oracle(tmp_path, images, exe, r, "wet")
    assert result["rc"] == 3 and result["error"].strip() == "1"
    exe.write_text('#!/bin/sh\necho "$@" >&2\nexit 3\n')
    result = fc.run_oracle(tmp_path, images, exe, r, "wet", extra=("--sy-pitch-link",))
    assert result["error"].strip().endswith("--sy-pitch-link")


def test_an_organ_program_gets_the_swell_pedal_up_unless_the_script_moves_it() -> None:
    args = fc.oracle_config(row(["organ"]), "wet")
    assert args[args.index("--cc") + 1] == f"{fc.SWELL_TICK}:4:127"
    assert "--cc" not in fc.oracle_config(row(["synth"]), "wet")
    moved = fc.oracle_config(row(["organ"]), "wet", ["1200:cc:4:64", *fc.events()])
    assert [moved[i + 1] for i, a in enumerate(moved) if a == "--cc"] == ["1200:4:64"]
