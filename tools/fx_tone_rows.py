#!/usr/bin/env python3
"""Which Amp tone stack routine each FX unit installs, and at what frame rate its words work.

The FX image holds two routines for the Amp EQ: a 2-frame one (FX core 1 `0x124D68`, core 2
`0x1243F4`, organ copy `0x1250CF`) and a 4-frame one (`0x124E0B`, `0x124497`, `0x125172`).

* `rows DIR`: reads the ARM boot message scripts (`tools/arm_bulk_tables.py capture`, local only)
  and lists every word that installs one of them, plus the unit contexts that hold the piano or
  synth treble pole word, in address order.
* `rate`: from the committed words (`docs/research/data/fx-param-fits.csv`), the response of the
  piano words at `F` against the synth words at `2 F`.
* `chain`: how far the chain's piano words at `F`, in either routine, are from the synth unit
  (4-frame routine, synth words, `2 F`).

    python tools/fx_tone_rows.py rows target/bulk
    python tools/fx_tone_rows.py rate
    python tools/fx_tone_rows.py chain

Note: `docs/research/fx-eq-words.md` s8. Addresses, counts and dB only (D20, D128).
"""

from __future__ import annotations

import argparse
import cmath
import csv
import math
import struct
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
FITS = REPO / "docs/research/data/fx-param-fits.csv"
#: VERIFIED: `docs/research/dsp-frame-rate.md`.
FRAME_RATE = 43402.34375
#: VERIFIED: `tools/organ_amp_copies.py` (byte copies). Routine pc to frames per call.
ROUTINES = {
    0x124D68: 2, 0x1243F4: 2, 0x1250CF: 2,
    0x124E0B: 4, 0x124497: 4, 0x125172: 4,
}  # fmt: skip
SCRIPTS = ("fx_core1", "fx_core2", "pno_core1")


def words_of(script: str) -> dict[int, int]:
    """Last value per DSP word of a `PASS ADDR WORD` replay script."""
    out = {}
    for line in script.splitlines():
        _, addr, word = line.split()
        out[int(addr, 16)] = int(word, 16)
    return out


def samples(rows: list[dict], name: str, offset: int, kind: str) -> dict[int, int]:
    """`{knob value: word}` of parameter `name` at context `offset` for the unit `kind`, Amp type 1
    of the piano / synth tone list."""
    for r in rows:
        if (
            (r["slot"], r["type"], r["list"]) == ("Amp", "1", "0xc04438d8")
            and r["id"].endswith(name)
            and int(r["ctx"]) == offset
            and kind in r["kinds"].split("+")
        ):
            return {int(k): int(v, 16) for k, v in (s.split(":") for s in r["samples"].split(";"))}
    raise KeyError((name, offset, kind))


def fit_rows(path: Path = FITS) -> list[dict]:
    with open(path, newline="") as f:
        return list(csv.DictReader(f))


def installs(words: dict[int, int]) -> list[tuple[int, int, int]]:
    """`(address, routine pc, frames per call)` of every tone stack install, by address."""
    return [(a, w, ROUTINES[w]) for a, w in sorted(words.items()) if w in ROUTINES]


def unit_contexts(words: dict[int, int], rows: list[dict]) -> list[tuple[int, str]]:
    """`(address, kind)` of every word equal to the neutral treble pole (`c[-0x1C]`) of the piano
    or synth unit: the unit kinds of the contexts, by address."""
    pole = {samples(rows, "kAmpTreble", -28, k)[0]: k for k in ("piano", "synth")}
    return [(a, pole[w]) for a, w in sorted(words.items()) if w in pole]


def f32(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word))[0]


def response_db(rows: list[dict], kind: str, knob: str, value: int, hz: float, fs: float) -> float:
    """Gain in dB at `hz` of the 2-frame tone stack's recurrence (`fx/fw_tone_stack.rs`) at frame
    rate `fs` with the `kind` words of `knob` (`bass`, `treble` or `mid`) at `value`, the other
    knobs neutral, mid frequency at its captured default."""
    z = cmath.exp(-2j * math.pi * hz / fs)

    def word(name: str, offset: int, v: int = 0) -> float:
        return f32(samples(rows, name, offset, kind)[v])

    if knob == "mid":
        step, damp, mix = (word("kAmpMid", o, value) for o in (-31, -23, -24))
        # z_n = z_(n-1) + B w_(n-1); w_n = w_(n-1) + B ((x_n + x_(n-1)) / 2 - z_n - C w_(n-1))
        low_of_w = step * z / (1 - z)
        band = step * (1 + z) / 2 / (1 - z * (1 - step * damp) + step * low_of_w)
        return 20 * math.log10(abs(1 + mix * band))
    bass, treble = (value, 0) if knob == "bass" else (0, value)
    feed, pole = word("kAmpBass", -32, bass), word("kAmpBass", -20, bass)
    gain, e = word("kAmpTreble", -27, treble), word("kAmpTreble", -28, treble)
    smoothed = pole / (1 - (1 - pole) * z)
    level = (1 - e) / 2
    shelf = level - level * (1 + e) * z / (1 + e * z)  # d / y with q_n = r_n + E d_n
    return 20 * math.log10(abs((1 + feed * smoothed) * (1 + gain * shelf)))


RATE_CASES = tuple((knob, v) for knob in ("bass", "treble", "mid") for v in (60, -60))
RATE_HZ = (50, 100, 200, 500, 1000, 1500, 2000, 4000, 8000, 12000, 16000)


def rate_table(rows: list[dict]) -> list[tuple[str, int, float, float]]:
    """`(knob, value, worst |synth at 2F - piano at F|, worst |synth at F - piano at F|)` in dB."""
    out = []
    for knob, v in RATE_CASES:
        at = [response_db(rows, "piano", knob, v, hz, FRAME_RATE) for hz in RATE_HZ]
        worst = [
            max(
                abs(response_db(rows, "synth", knob, v, hz, fs) - p)
                for hz, p in zip(RATE_HZ, at, strict=True)
            )
            for fs in (2 * FRAME_RATE, FRAME_RATE)
        ]
        out.append((knob, v, worst[0], worst[1]))
    return out


CHAIN_CASES = ((60, 60, 0), (-60, -60, 0), (60, -60, 0), (-60, 60, 0), (60, 60, 60))
CHAIN_HZ = (20, 50, 100, 200, 400, 700, 1000, 1500, 2000, 4000, 8000, 12000)


def tone_impulse(
    rows: list[dict], kind: str, knobs: tuple[int, int, int], frames: int, n: int
) -> list[float]:
    """First `n` samples of the impulse response of the `frames`-frame routine with the `kind`
    words of `knobs` = `(bass, mid, treble)`: the recurrences of `fx/fw_tone_stack.rs`."""
    bass, mid, treble = knobs

    def word(name: str, offset: int, v: int) -> float:
        return f32(samples(rows, name, offset, kind)[v])

    feed, pole = word("kAmpBass", -32, bass), word("kAmpBass", -20, bass)
    gain, e = word("kAmpTreble", -27, treble), word("kAmpTreble", -28, treble)
    step, damp, mix = (word("kAmpMid", o, mid) for o in (-31, -23, -24))
    level = (1 - e) / 2
    u = z = w = prev = q = 0.0
    out = []
    for k in range(n):
        x = 1.0 if k == 0 else 0.0
        if frames == 2:
            u += pole * (x - u)
            s = x + feed * u
            z += step * w
            w += step * ((s + prev) / 2 - z - damp * w)
            r = level * (s + mix * w)
            d = r - q
            q = r + e * d
            out.append(s + mix * w + gain * d)
            prev = x
        else:
            r = x * level
            d = r - q
            q = r + d * e
            s = x + d * gain
            z += w * step
            w += step * ((s + prev) / 2 - z - w * damp)
            y = s + w * mix
            u += pole * (y - u)
            out.append(y + u * feed)
            prev = s
    return out


def magnitude_db(h: list[float], hz: float, fs: float) -> float:
    step = cmath.exp(-2j * math.pi * hz / fs)
    total, z = 0j, 1 + 0j
    for v in h:
        total += v * z
        z *= step
    return 20 * math.log10(abs(total))


def chain_error(rows: list[dict], knobs: tuple[int, int, int], frames: int) -> float:
    """Worst dB over `CHAIN_HZ` between the piano words at `F` in the `frames`-frame routine and
    the synth unit (4-frame routine, synth words, `2 F`)."""
    unit = tone_impulse(rows, "synth", knobs, 4, 24000)
    chain = tone_impulse(rows, "piano", knobs, frames, 12000)
    return max(
        abs(magnitude_db(chain, hz, FRAME_RATE) - magnitude_db(unit, hz, 2 * FRAME_RATE))
        for hz in CHAIN_HZ
    )


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("rows").add_argument("bulk", type=Path, help="arm_bulk_tables.py output")
    sub.add_parser("rate")
    sub.add_parser("chain")
    a = ap.parse_args(argv)
    rows = fit_rows()
    if a.cmd == "chain":
        print("bass mid treble  2-frame  4-frame (worst dB against the synth unit)")
        for knobs in CHAIN_CASES:
            two, four = (chain_error(rows, knobs, frames) for frames in (2, 4))
            print(f"{knobs[0]:4} {knobs[1]:3} {knobs[2]:6}  {two:7.2f}  {four:7.2f}")
        return 0
    if a.cmd == "rate":
        print("knob value  synth@2F-piano@F  synth@F-piano@F (worst dB)")
        for knob, v, double, single in rate_table(rows):
            print(f"{knob:6} {v:4}  {double:6.2f}  {single:6.2f}")
        return 0
    for name in SCRIPTS:
        words = words_of((a.bulk / f"{name}.script").read_text())
        for addr, pc, frames in installs(words):
            print(f"{name} {addr:#x} installs {pc:#x} ({frames} frames)")
        for addr, kind in unit_contexts(words, rows):
            print(f"{name} {addr:#x} holds the {kind} treble pole")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
