"""Shared pieces of the delay feedback effect tools (`fx_delay_chorus`, `_space`, `_vibe`, `_flam`).

The delay unit installs two stage records on one buffer: the delay routine, then the feedback
effect. `Edits` turns an effect on in the booted ARM firmware and keeps every written word;
`run_alone` puts one effect routine in the first record of the live oracle, with nothing after it.
"""

from __future__ import annotations

import struct
import subprocess
import tempfile
from pathlib import Path

import fx_pe

RECORD = 0xB63EE  # first stage record of the synth unit 0: routine, input, state, link
END_LINK = 0xB62EE  # the link of the effect record
DLY_DRY = 0xC1D0A + 4  # delay context `c[4]` of the synth unit 0: the dry gain
ENABLE, EDIT = 40_000_000, 8_000_000  # instruction windows of one ARM edit


def as_f32(x: float) -> float:
    return struct.unpack("<f", struct.pack("<f", x))[0]


def word_f32(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word & 0xFFFF_FFFF))[0]


def relative_rms(got: list[float], reference: list[float]) -> float:
    """RMS of the difference over RMS of `reference`. A silent reference is a failed run, not a
    match: the checks drive noise through the routine, so it scores infinity."""
    energy = sum(w * w for w in reference)
    error = sum((g - w) ** 2 for g, w in zip(got, reference))
    return (error / energy) ** 0.5 if energy else float("inf")


def stored(x: float) -> float:
    """`x` after one trip through the 16-bit line."""
    bits = struct.unpack("<I", struct.pack("<f", x))[0]
    return struct.unpack("<f", struct.pack("<I", fx_pe.funpack(fx_pe.fpack(bits))))[0]


def boot_words(script: str, state: int, below: int = 0x40) -> dict[int, int]:
    """The boot script words `state - below .. state - 1`, by address."""
    out = {}
    for line in script.split("\n"):
        p = line.split()
        if len(p) >= 3 and state - below <= int(p[-2], 16) < state:
            out[int(p[-2], 16)] = int(p[-1], 16)
    return out


def alone(routine: int, state: int) -> list[tuple[int, int]]:
    """Record words that run `routine` alone on the pass input."""
    return [(RECORD, routine), (RECORD + 2, state), (RECORD + 3, END_LINK)]


class Edits:  # pragma: no cover - needs the booted firmware
    """Effect edits of one unit, keeping every written word."""

    def __init__(self, rig, unit: int):
        self.rig = rig
        self.address, _ = rig.reset(unit, True)
        self.words: dict[int, int] = {}

    def set(self, name: str, value: int) -> None:
        window = ENABLE if name.endswith("Enable") else EDIT
        for m in self.rig.set(self.address, "Edt_Effects_" + name, value, window):
            self.words[m.dm_word] = m.word2


def delay_edits(rig, unit: int, delay_type: int) -> Edits:  # pragma: no cover - firmware
    """A delay unit with the feedback effect `delay_type` on."""
    e = Edits(rig, unit)
    e.set("kDlyFbFxType", delay_type)
    e.set("kDlyEnable", 1)
    return e


def run_oracle(ns, words: list[tuple[int, int]], signal):  # pragma: no cover - needs the oracle
    """Stereo output of `signal` with `words` poked before the first pass."""
    import fx_oracle_live as live
    import numpy as np

    with tempfile.TemporaryDirectory() as tmp:
        live.write_wav(Path(tmp) / "in.wav", signal)
        script = Path(tmp) / "words.script"
        script.write_text("".join(f"0 0x{a:x} 0x{w:x}\n" for a, w in words))
        wav = Path(tmp) / "out.wav"
        subprocess.run(
            [str(ns.sharc), str(ns.image), "--core", "1", "--passes", str(len(signal) // 4)]
            + ["--script", str(script), "--in-wav", str(Path(tmp) / "in.wav")]
            + ["--wav", str(wav)],
            check=True,
            capture_output=True,
        )
        return live.read_wav(wav).astype(np.float32)
