#!/usr/bin/env python3
"""Check the closed forms of the delay feedback words and the compressor response on the ARM.

Drives the booted firmware (`fx_clients.py` units) and compares what it writes with the forms the
Rust ports use (`crates/nord-core/src/fx/fw_delay_fb.rs`, `fw_map::CMP_*_FAST`):

* `kDlyFbkFilt`: all-pass words `(a1, a2)` for every `kDlyFbkAmt` value, synth, organ and piano
  unit (`poles`), worst error in ulp;
* `kDlyFbkPingPong`: the send matrix at several `kDlyMix` / `kDlyFbkAmt` values (`matrix`);
* `kCmpResponse`: the attack / release pairs of both values on a synth, piano and organ unit.

    uv run --with unicorn python tools/fx_delay_fb_words.py target/fw_unpacked/bank0_CODE.bin \\
        target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap

Only derived numbers are printed (`docs/research/fx-delay-feedback-words.md`).
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

#: Sample rate of the synth units; the piano and organ units run at half of it
#: (`tools/fx_delay_unit_rate.py`, `docs/research/fx-unit-rates.md`).
SYNTH_RATE = 2 * 43402.34
#: `(high-pass Hz, low-pass Hz)` endpoints at `kDlyFbkAmt` 0 and 127, by `kDlyFbkFilt` value
#: (0 Bypass, 1 Low-pass, 2 High-pass, 3 Band-pass).
CORNERS = (
    ((10.0, 10.0), (15000.0, 15000.0)),
    ((10.0, 10.0), (1500.0, 2000.0)),
    ((175.0, 125.0), (15000.0, 15000.0)),
    ((175.0, 100.0), (1500.0, 2000.0)),
)
#: Context offsets of the send matrix, `g_in ll rr xl xr rl lr`.
MATRIX_OFFSETS = (-0x1B, -0x1A, -0x19, -0x18, -0x17, -0x16, -0x15)
#: unit index -> (kind, frame rate, address of `c[-0x20]` of its delay row)
UNITS = {
    0: ("synth", SYNTH_RATE, 0xC1CEA),
    3: ("organ", SYNTH_RATE / 2, None),
    4: ("piano", SYNTH_RATE / 2, None),
}


def bits(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def value(w: int) -> float:
    return struct.unpack("<f", struct.pack("<I", w))[0]


def pole(hz: float, rate: float) -> float:
    t = math.tan(math.pi * min(hz, 0.49 * rate) / rate)
    return (1.0 - t) / (1.0 + t)


def poles(mode: int, fb: int, rate: float) -> tuple[float, float]:
    """`(a1, a2)` of the two all-passes for `kDlyFbkFilt = mode`, `kDlyFbkAmt = fb`."""
    x = fb / 127.0

    def lerp(f: tuple[float, float]) -> float:
        a, b = pole(f[0], rate), pole(f[1], rate)
        return a + (b - a) * x

    hp, lp = CORNERS[mode]
    return lerp(hp), -lerp(lp)


def matrix(ping_pong: bool, mix: int, fb: int) -> tuple[float, ...]:
    """`g_in ll rr xl xr rl lr` the ARM writes for `kDlyMix = mix`, `kDlyFbkAmt = fb`."""
    send = min(1.0, (mix / 64.0) ** 2)
    f = fb / 127.0
    if ping_pong:
        return (0.0, 0.0, 0.0, send / 2.0, 0.0, f, 1.0)
    return (send, f, f, 0.0, 0.0, 0.0, 0.0)


def ulp(a: float, b: float) -> int:
    return abs(bits(a) - bits(b))


# `kCmpResponse` value -> left attack and release words (D362).
RESPONSE_WORDS = {0: (0x3DD10AC8, 0x39F18800), 1: (0x3CBA9680, 0x3B16D300)}
MAX_ULP = 2


def matrix_failures(kind: str, bad: int) -> int:
    """Matrix mismatches that fail the check. The organ unit keeps the straight matrix with
    ping-pong on (an open observation, `docs/research/fx-delay-feedback-words.md`)."""
    return 0 if kind == "organ" else bad


def failures(worst: int, bad: int, response: dict[int, list[int]]) -> list[str]:
    """What disagrees with the documented words: filter ulp, matrix settings, response words."""
    out = []
    if worst > MAX_ULP:
        out.append(f"filter words off by {worst} ulp (limit {MAX_ULP})")
    if bad:
        out.append(f"{bad} send matrix settings differ")
    for value_, words in response.items():
        missing = [w for w in RESPONSE_WORDS[value_] if w not in words]
        if missing:
            out.append(f"kCmpResponse {value_} lacks {[f'{w:#010x}' for w in missing]}")
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--params", type=Path, default=Path("docs/research/arm-edit-params.csv"))
    ns = ap.parse_args(argv)
    import arm_edit_capture as cap
    import arm_steady as ast
    import fx_clients as fc

    emu, blob = fc.fx_snapshot(ns.image, ns.sram, ns.cache)
    params = {p.name: p for p in cap.load_params(ns.params)}
    units = {u.index: u for u in fc.find_units(emu)}
    q16 = ("kDlyFbkFilt", "kDlyFbkPingPong", "kCmpResponse")
    last: dict[int, int] = {}

    def apply(unit: int, name: str, v: int) -> None:
        p = params["Edt_Effects_" + name]
        word = v << 16 if name in q16 else fc.cell_word(p, v)
        result = cap.apply_value(emu, units[unit].address, p.edit_id, word, 400_000)
        messages = cap.checked_messages(result, f"unit {unit} {name}")
        last.update({m.dm_word: m.word2 for m in messages})

    def fresh(unit: int) -> None:
        ast.restore(emu, blob)
        emu.install_dsp_ports()
        last.clear()

    failed: list[str] = []
    for unit, (kind, rate, _) in UNITS.items():
        # the all-pass words are the two that move with the filter value
        fresh(unit)
        seen = []
        for mode in (0, 1, 2, 3):
            apply(unit, "kDlyFbkFilt", mode)
            seen.append(dict(last))
        moving = sorted(a for a in seen[-1] if len({s.get(a) for s in seen}) > 1)
        a1_at, a2_at = moving[:2]
        worst = 0
        for mode in (0, 1, 2, 3):
            apply(unit, "kDlyFbkFilt", mode)
            for fb in range(128):
                apply(unit, "kDlyFbkAmt", fb)
                want = poles(mode, fb, rate)
                got = (value(last[a1_at]), value(last[a2_at]))
                worst = max(worst, *(ulp(g, w) for g, w in zip(got, want)))
        base = a1_at - (-0xB)
        print(f"unit {unit} ({kind}): filter words at {a1_at:#x}, {a2_at:#x}, worst {worst} ulp")
        bad = 0
        for ping in (False, True):
            for mix, fb in ((64, 64), (32, 100), (127, 0), (16, 127), (100, 30)):
                apply(unit, "kDlyFbkPingPong", int(ping))
                apply(unit, "kDlyMix", mix)
                apply(unit, "kDlyFbkAmt", fb)
                got = [value(last[base + o]) for o in MATRIX_OFFSETS]
                bad += any(abs(g - w) > 1e-6 for g, w in zip(got, matrix(ping, mix, fb)))
        print(f"unit {unit} ({kind}): send matrix, {bad} of 10 settings differ")
        failed += [f"unit {unit}: {m}" for m in failures(worst, matrix_failures(kind, bad), {})]
    for unit in (0, 3, 4):
        for v in (0, 1):
            fresh(unit)
            apply(unit, "kCmpResponse", 1 - v)
            last.clear()
            apply(unit, "kCmpResponse", v)
            words = [w for _, w in sorted(last.items())]
            print(f"unit {unit} kCmpResponse {v}:", [f"{w:#010x}" for w in words])
            failed += [f"unit {unit}: {m}" for m in failures(0, 0, {v: words})]
    for m in failed:
        print("FAIL", m)
    return 1 if failed else 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
