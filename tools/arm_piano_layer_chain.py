#!/usr/bin/env python3
"""Run the piano layer level chain of the firmware end to end: edit event -> DSP words.

`docs/research/piano-layer-law-chain.md` (D281). The handler `0xC011A7A4` (ids `0xB7`, `0xB8`)
stores `(v / 127)^2` and tail-calls the sender `0xC023195C(mixer, layer, slot)`.
`tools/arm_layer_level.py` stubbed that sender; here the real sender runs on the real
mixer object of the settled ARM emulator, so the printed words are what the firmware writes to
the DSPs for a piano layer level `v`:

    uv run --with unicorn --with capstone python tools/arm_piano_layer_chain.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
        --cache target/settled.snap

Exit status 1 when a word differs from `expected_word` (the law the native core applies).
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import arm_layer_level as ll
import arm_master_level as ml

# VERIFIED (run, `docs/research/piano-layer-law-chain.md`): (layer, slot selector, edit id,
# event kind) of the two piano layers A and B, and the DSP the sender writes for each with the
# Reverb GLOBAL flag off: FX core 1 / core 2, the records `0xC2892` / `0xC2801`, words `+1`, `+2`.
LAYERS = (
    ("A", 0, 0, 0xB7, 7, "FX", 1, (0xC2893, 0xC2894)),
    ("B", 1, 2, 0xB8, 0xC, "FX", 2, (0xC2802, 0xC2803)),
)
# VERIFIED (run, `piano-receiver-scale.md` s6.2): the scale cell of the piano rows (1.0 with the
# Reverb GLOBAL flag off, 2.5 with it on).
SCALE_FLAG_OFF = 1.0
SCALE_FLAG_ON = 2.5
LEVELS = (0, 1, 2, 10, 32, 63, 64, 100, 126, 127)


def f32(x: float) -> float:
    return struct.unpack("<f", struct.pack("<f", x))[0]


def expected_sent(value: int, reverb_global: bool = False) -> float:
    """Word the sender writes for layer level `value`: `(v / 127)^2` (sentinel `-0.05` at 0) times
    the scale cell, in float32 as the soft-float multiply rounds it."""
    scale = SCALE_FLAG_ON if reverb_global else SCALE_FLAG_OFF
    return f32(ll.expected_word(value) * scale)


def native_gain(value: int) -> float:
    """Gain the native core applies to the piano fader at level `value` (`layer_gain`)."""
    x = value / 127.0
    return x * x


def firmware_effective_gain(word: float) -> float:
    """FX consumer steady state `g = max(t, 0)` (`piano-receiver-scale.md` s6.2); negative mutes."""
    return max(word, 0.0)


def run_chain(emu, mixer: int, layer: int, sel: int, eid: int, kind: int, value: int, flag: int):  # noqa: ANN001  # pragma: no cover
    this, event, cell = ll.SCRATCH, ll.SCRATCH + 0x1000, ll.SCRATCH + 0x2000
    emu.uc.mem_write(mixer + 0x5B8 + layer, bytes([flag]))  # `[mixer + layer + 0x5B8]`
    for off in (0x344, 0x40C):  # clear the sent-word memos so every word is sent
        for i in range(50):
            emu.write32(mixer + off + 4 * (25 * layer + i), 0x12345678)
    emu.write_bytes(this, bytes(0x200))
    emu.write_bytes(event, bytes(0x40))
    emu.write32(this + 0x64, sel)
    emu.write32(this + 0x8C, layer)
    emu.write32(this + 0x98, mixer)
    emu.write32(event + 0xC, kind)
    emu.write32(cell, (value << 16) & 0xFFFFFFFF)
    emu.clear_messages()
    emu.call(ll.PIANO_HANDLER, this, event, eid, cell)
    return [(m.chip, m.core, m.dm_word, ml.bits_f32(m.word2)) for m in emu.messages]


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    import arm_edit_capture as cap

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path, nargs="?")
    ap.add_argument("--cache", type=Path)
    ns = ap.parse_args(argv)
    emu, _blob = cap.settled_emulator(ns.image, ns.sram, ns.cache)
    mixer = emu.read32(ml.MIXER_GLOBAL)
    emu.uc.mem_map(ll.SCRATCH, 0x10000)
    bad = 0
    for flag in (0, 1):
        for name, layer, sel, eid, kind, chip, core, words in LAYERS:
            for v in LEVELS:
                sent = run_chain(emu, mixer, layer, sel, eid, kind, v, flag)
                want = expected_sent(v, bool(flag))
                ok = len(sent) == 2 and all(
                    s[0] == chip and s[1] == core and abs(s[3] - want) <= 1e-6 * max(1.0, abs(want))
                    for s in sent
                )
                targets = tuple(s[2] for s in sent)
                if flag == 0:
                    ok = ok and targets == words
                bad += not ok
                got = sorted({round(s[3], 7) for s in sent})
                print(
                    f"reverb_global {flag} piano {name} v={v:3d}: {chip} core {core} "
                    f"words {[hex(t) for t in targets]} sent {got} expected {want:.7f} "
                    f"native {native_gain(v) * (SCALE_FLAG_ON if flag else 1):.7f} "
                    f"{'ok' if ok else 'MISMATCH'}"
                )
    return 1 if bad else 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
