#!/usr/bin/env python3
"""Check the pedal and pitch stick laws of `engine/control_laws.rs` against the ARM firmware.

The settled firmware emulator (`arm_keydown` rig) is fed MIDI over UART2 and the DSP words it
writes are compared with the law. Only error figures are printed: no firmware table is stored.

    uv run --with unicorn python tools/arm_control_laws.py swell  CODE SRAM --cache SNAP
    uv run --with unicorn python tools/arm_control_laws.py volume CODE SRAM --cache SNAP
    uv run --with unicorn python tools/arm_control_laws.py bend   CODE SRAM --cache SNAP \
        --ns4b "<backup>.ns4b"

`swell`: `CC4` = 0..127 against `520 v^2 / 2^23` (bit exact). `volume`: `CC7` = 0..127 against the
knot law (dB). `bend`: the step word of a sounding piano voice (`Edt_Pno_kPStickEnable` = 1)
against `floor((value - 8192) * 200 / 8192)` cents. Exit code 1 when a law misses.

Evidence: `docs/research/arm-control-laws.md` (OS v1.66).
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# VERIFIED (run): organ swell word of layer A and FX core 1 output gain word written for CC4 / CC7.
SWELL_DM = 0xB450D
VOLUME_DM = 0xC2893
# VERIFIED (run): step word of the first SMP voice of a note (rewritten on every bend).
STEP_DM = 0x93909
# VERIFIED (`arm-edit-params.csv`): `Edt_Pno_kPStickEnable`.
PSTICK_ENABLE_ID = 0x14F
CC_SWELL, CC_VOLUME = 4, 7
BEND_CENTRE = 8192
BEND_RANGE_SEMITONES = 2
# Knots of the Rust law (`TAPER_KNOT_AT` / `TAPER_KNOT_GAIN`).
TAPER_KNOTS = (
    (1, 0.0023123976),
    (16, 0.02113489),
    (32, 0.062994115),
    (48, 0.13385977),
    (64, 0.23621093),
    (80, 0.34645754),
    (96, 0.50396454),
    (112, 0.724436),
    (127, 1.0),
)
VOLUME_TOLERANCE_DB = 1e-4
BEND_TOLERANCE_CENTS = 0.01


def swell_word(v: int) -> float:
    n = 0x7FFFFF if v >= 127 else 520 * v * v
    return n / 8388608.0


def volume_taper(v: int) -> float:
    """Gain of `CC7` = v: geometric between the knots, 0 at 0."""
    if v <= 0:
        return 0.0
    v = min(v, 127)
    for (a, ga), (b, gb) in zip(TAPER_KNOTS, TAPER_KNOTS[1:]):
        if v == b:
            return gb
        if v < b:
            return ga * (gb / ga) ** ((v - a) / (b - a))
    return 1.0


def bend_cents(value: int, semitones: int = BEND_RANGE_SEMITONES) -> int:
    return math.floor((value - BEND_CENTRE) * semitones * 100 / BEND_CENTRE)


def as_float(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word))[0]


def swell_misses(words: dict[int, int]) -> list[int]:
    """Pedal values whose DSP word differs from the law in any bit."""
    return [
        v
        for v, w in sorted(words.items())
        if struct.pack("<f", swell_word(v)) != w.to_bytes(4, "little")
    ]


def volume_error_db(words: dict[int, int]) -> float:
    """Largest gap in dB between the DSP words and the knot law (`inf` if 0 is not muted)."""
    worst = 0.0
    for v, w in words.items():
        got, law = as_float(w), volume_taper(v)
        if not math.isfinite(got):
            worst = math.inf
        elif law == 0.0 or got <= 0.0:
            worst = max(worst, 0.0 if got == law else math.inf)
        else:
            worst = max(worst, abs(20.0 * math.log10(got / law)))
    return worst


def bend_error_cents(words: dict[int, int]) -> float:
    """Largest gap in cents between the step ratio and the floor law (`words[8192]` = centre)."""
    centre = words[BEND_CENTRE]
    return max(abs(1200.0 * math.log2(w / centre) - bend_cents(v)) for v, w in words.items())


def bend_values() -> list[int]:
    """The centre first (the step is rewritten on a change), then the sweep and the centre edges."""
    edges = {1, 8128, 8191, 8193, 8256, 16383}
    return [BEND_CENTRE, *sorted(set(range(0, 16384, 256)) | edges)]


def last_word(messages: list, dm: int) -> int | None:
    found = [m.word2 for _t, m in messages if m.dm_word == dm]
    return found[-1] if found else None


def sweep_cc(rig, cc: int, dm: int, ticks: int = 40) -> dict[int, int]:  # noqa: ANN001
    """DSP word at `dm` for `cc` = 126..0 and 127 (the pedal starts at its own default)."""
    out: dict[int, int] = {}
    for v in [*range(126, -1, -1), 127]:
        rig.send(bytes([0xB0, cc, v]))
        word = last_word(rig.tick(ticks), dm)
        if word is None:
            raise SystemExit(f"no write to {dm:#x} for CC{cc} = {v}")
        out[v] = word
    return out


def sweep_bend(rig, ticks: int = 30) -> dict[int, int]:  # noqa: ANN001
    """Step word per bend value while a note is held; the centre keeps the note-on value."""
    rig.send(bytes([0x90, 60, 90]))
    word = last_word(rig.tick(200), STEP_DM)
    out: dict[int, int] = {}
    for value in bend_values()[1:]:
        rig.send(bytes([0xE0, value & 127, value >> 7]))
        word = last_word(rig.tick(ticks), STEP_DM) or word
        out[value] = word
    rig.send(bytes([0xE0, 0, BEND_CENTRE >> 7]))
    out[BEND_CENTRE] = last_word(rig.tick(ticks), STEP_DM) or word
    return out


def load_piano(rig, ns4b: Path, npno: str) -> None:  # noqa: ANN001  # pragma: no cover - firmware
    import arm_edit_capture as ec
    import arm_piano_load as pl

    raw = pl.read_npno(ns4b, npno)
    pl.LibraryStub({1: pl.device_image(raw, "Library.npno")}, pl.KIND_FULL).install(rig.emu)
    pl.load_sound(rig.emu, pl.managers(rig.emu)[0], 1)
    pl.select_sound(rig.emu, 1)
    pl.install_dsp_ready(rig.emu)
    rig.tick(2)
    for store in ec.find_stores(rig.emu):
        if ec.value_cell(rig.emu, store.address, PSTICK_ENABLE_ID) is not None:
            ec.apply_value(rig.emu, store.address, PSTICK_ENABLE_ID, 1)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    import arm_keydown as kd

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("law", choices=("swell", "volume", "bend"))
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--ns4b", type=Path)
    ap.add_argument("--npno", default="Piano/Grand/Velvet Grand Med 6.1.npno")
    ns = ap.parse_args(argv)
    rig = kd.build_rig(ns.image, ns.sram, ns.cache)
    rig.tick(3)
    if ns.law == "swell":
        misses = swell_misses(sweep_cc(rig, CC_SWELL, SWELL_DM))
        print(f"swell: 128 values, {len(misses)} differ from 520 v^2 / 2^23 {misses[:8]}")
        return 1 if misses else 0
    if ns.law == "volume":
        err = volume_error_db(sweep_cc(rig, CC_VOLUME, VOLUME_DM))
        print(f"volume: 128 values, max error {err:.2e} dB")
        return 1 if err > VOLUME_TOLERANCE_DB else 0
    if ns.ns4b is None:
        ap.error("bend needs --ns4b")
    load_piano(rig, ns.ns4b, ns.npno)
    words = sweep_bend(rig)
    err = bend_error_cents(words)
    print(f"bend: {len(words)} values, max error {err:.2e} cents")
    return 1 if err > BEND_TOLERANCE_CENTS else 0


if __name__ == "__main__":
    sys.exit(main())
