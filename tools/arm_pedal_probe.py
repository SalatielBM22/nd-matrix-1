#!/usr/bin/env python3
"""Pedal probe of the firmware (ARM harness): sustain value law, sostenuto, soft pedal.

Plays scripted steps (`cc:<number>:<value>:<ticks>`, `on:<note>:<velocity>:<ticks>`,
`off:<note>:0:<ticks>`) through the real firmware (library stub, real loader, binder and key
path, as `arm_piano_keyup.py`) and prints, per step, the SMP voice record writes the ARM makes
(hold word, release, voice start with level `F15` and rate `F17`, crossfade ramps `F3`). Findings:
`docs/research/pedals-firmware.md`.

    uv run --with unicorn python tools/arm_pedal_probe.py target/fw_unpacked/bank0_CODE.bin \
        target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap \
        --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
        --npno "Piano/Grand/Velvet Grand Med 6.1.npno" \
        --preset sustain-law:64 --preset soft:90:60 --preset sostenuto:66:two

Presets (`PRESETS`): `sustain-law:N` (note on, CC64 = N from up, 127, N from down, 0), `soft:V:NOTE`
(CC67 down, then note-on at velocity V; run `plain:V:NOTE` for the level without the pedal),
`plain:V:NOTE`, `sostenuto:CC:before|after|two` (CC66 value CC around a note) and `soft-cc:N`
(CC67 = N, then a note). `--steps` takes explicit steps. One run is minutes of emulation per
scenario; run several processes in parallel (each needs its own `--cache` copy). Only derived
numbers are printed (no file bytes).
"""

from __future__ import annotations

import argparse
import math
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

import arm_piano_keyup as pk

OCTAVE_STEPS = 60  # VERIFIED (run): the level index of the piano level methods is 1/60 octave
SOFT_PEDAL_CC, SOSTENUTO_CC, SUSTAIN_CC = 67, 66, 64
CC_FULL, CC_HALF, CC_UP = 127, 64, 0


@dataclass(frozen=True)
class Step:
    """One scripted step: `kind` is `cc`, `on` or `off`; `a` is the CC number or the note, `b`
    the CC value or the velocity; the step is followed by `ticks` timer ticks of 41.67 us."""

    kind: str
    a: int
    b: int
    ticks: int


def parse_step(text: str) -> Step:
    """`kind:a:b:ticks` as a `Step`; a malformed step raises `ValueError`."""
    parts = text.split(":")
    if len(parts) != 4 or parts[0] not in ("cc", "on", "off"):
        raise ValueError(f"step {text!r}: want cc|on|off:a:b:ticks")
    kind, a, b, ticks = parts[0], int(parts[1]), int(parts[2]), int(parts[3])
    if not (0 <= a < 128 and 0 <= b < 128 and ticks > 0):
        raise ValueError(f"step {text!r}: a and b are 0..127 and ticks is positive")
    return Step(kind, a, b, ticks)


def step_bytes(step: Step) -> bytes:
    """UART2 bytes of a step (channel 0)."""
    if step.kind == "cc":
        return bytes([0xB0, step.a, step.b])
    if step.kind == "on":
        return bytes([0x90, step.a, step.b])
    return bytes([0x80, step.a, 0])


def note_steps(velocity: int, note: int, pedal: Step | None, ticks: int = 300) -> list[Step]:
    """Optional pedal step (12 ticks to settle), then one note-on."""
    head = [pedal] if pedal else []
    return [*head, Step("on", note, velocity, ticks)]


def preset(spec: str) -> list[Step]:
    """Steps of a named preset (`PRESETS` in the module docstring)."""
    name, *args = spec.split(":")
    if name == "sustain-law":
        n = int(args[0])
        return [
            Step("on", 60, 90, 200),
            Step("cc", SUSTAIN_CC, n, 300),
            Step("cc", SUSTAIN_CC, CC_FULL, 300),
            Step("cc", SUSTAIN_CC, n, 300),
            Step("cc", SUSTAIN_CC, CC_UP, 300),
        ]
    if name in ("soft", "plain"):
        velocity, note = int(args[0]), int(args[1]) if len(args) > 1 else 60
        pedal = Step("cc", SOFT_PEDAL_CC, CC_FULL, 12) if name == "soft" else None
        return note_steps(velocity, note, pedal)
    if name == "soft-cc":
        return note_steps(90, 60, Step("cc", SOFT_PEDAL_CC, int(args[0]), 12))
    if name == "sostenuto":
        cc, where = int(args[0]), args[1]
        if where == "before":
            return [
                Step("cc", SOSTENUTO_CC, cc, 12),
                Step("on", 60, 90, 200),
                Step("off", 60, 0, 400),
                Step("cc", SOSTENUTO_CC, CC_UP, 1500),
            ]
        if where == "after":
            return [
                Step("on", 60, 90, 200),
                Step("cc", SOSTENUTO_CC, cc, 100),
                Step("off", 60, 0, 400),
                Step("cc", SOSTENUTO_CC, CC_UP, 1500),
            ]
        if where == "two":
            return [
                Step("on", 60, 90, 200),
                Step("cc", SOSTENUTO_CC, cc, 100),
                Step("on", 64, 90, 200),
                Step("off", 60, 0, 400),
                Step("off", 64, 0, 400),
                Step("cc", SOSTENUTO_CC, CC_UP, 1500),
            ]
    raise ValueError(f"unknown preset {spec!r}")


def level_steps(plain: float, soft: float) -> int:
    """How many 1/60 octave steps `soft` lies under `plain` (both voice levels `F15`), rounded:
    `round(-60 log2(soft / plain))`. 0 for equal levels; raises for a non-positive level."""
    if plain <= 0 or soft <= 0:
        raise ValueError("levels must be positive")
    return round(-OCTAVE_STEPS * math.log2(soft / plain))


def steps_to_db(steps: int) -> float:
    """dB of `steps` of 1/60 octave of amplitude: `-6.0206 * steps / 60`."""
    return -20.0 * math.log10(2.0) * steps / OCTAVE_STEPS


def summarize(evs: Sequence[pk.Event]) -> str:
    """One word for a phase: `hold` (a hold word written), `release` (a release with
    `F16 < 1` on a note voice, key-up start included), `damp` (only the 2 ms fast damp of the
    pool records), `ramp` (crossfade writes only), `none`."""
    kinds = {e.kind for e in evs}
    if "hold" in kinds:
        return "hold"
    if "start" in kinds:
        return "start"
    if any(e.kind == "release" and e.tau_ms and e.tau_ms > 10 for e in evs):
        return "release"
    if "release" in kinds:
        return "damp"
    if "ramp" in kinds:
        return "ramp"
    return "none"


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    import arm_keydown as kd
    import arm_piano_load as pl

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path, nargs="?")
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--npno", required=True)
    ap.add_argument("--preset", action="append", default=[])
    ap.add_argument("--steps", nargs="*", help="explicit steps `kind:a:b:ticks`")
    ns = ap.parse_args(argv)
    scripts = {spec: preset(spec) for spec in ns.preset}
    if ns.steps:
        scripts["steps"] = [parse_step(s) for s in ns.steps]
    raw = pl.read_npno(ns.ns4b, ns.npno)
    print(pk.CSV_HEADER)
    for name, steps in scripts.items():
        rig = kd.build_rig(ns.image, ns.sram, ns.cache)
        pl.LibraryStub({1: pl.device_image(raw, "Library.npno")}, pl.KIND_FULL).install(rig.emu)
        pl.load_sound(rig.emu, pl.managers(rig.emu)[0], 1)
        pl.select_sound(rig.emu, 1)
        pl.install_dsp_ready(rig.emu)
        rig.tick(2)
        clock = 0
        for i, step in enumerate(steps):
            rig.send(step_bytes(step))
            evs = pk.events(pk.decode_writes(rig.tick(step.ticks)))
            label = f"{step.kind}:{step.a}:{step.b}"
            lines = pk.rows(name, i, label, clock, evs)
            quiet = f"{name},{i},{label},{clock},{clock * pk.TICK_US:.0f},none,,,,,,"
            print("\n".join(lines) if lines else quiet)
            print(f"# {name} step {i} {label}: {summarize(evs)}")
            clock += step.ticks
    return 0


if __name__ == "__main__":
    sys.exit(main())
