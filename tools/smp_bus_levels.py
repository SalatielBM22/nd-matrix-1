#!/usr/bin/env python3
"""Held-window levels of an SMP bus tap file (`smp_bus.f32`, bean ns4-7d2q).

`tools/arm_dsp_live.py --bus-tap ADDR --bus-side --log DIR` writes the DM bus pair `ADDR`,
`ADDR + 1` of every audio interrupt (f32 little endian `L R`, integer words x 2^-29, unity with the
post stage ring: `piano-bus-convention.md` s2b). Layer A is the bus `0x9404E`, layer B `0x9405A`
(D230, D235). This module turns such a file into the level numbers of the census convention
(`tools/compare_core_lle.py`): mono mix `(L + R) / 2`, onset = first frame within 30 dB of the
file peak in a 2 ms RMS frame, RMS and peak over the held window 0.0875 to 0.2375 s after the
onset, in dB (the bus is the ring scale; the census reads ring dBFS as DAC dBFS, ASSUMED).

Provenance: EMPIRICAL (measurement code). The frame rate is VERIFIED (D211: 43,402.34 Hz).
"""

from __future__ import annotations

import math
import struct

#: SMP audio interrupt rate, Hz. VERIFIED: D211, `docs/research/smp-interrupt-rate.md`.
FRAME_RATE = 43_402.34
#: Layer bus pair addresses. VERIFIED: D230 (layer B `0x9405A`), D235 (layer A `0x9404E`).
LAYER_BUS = {"A": 0x9404E, "B": 0x9405A}
#: Held window after the onset, seconds (convention of `compare_core_lle.py`).
HELD_FROM_S, HELD_TO_S = 0.0875, 0.2375
#: Onset: first 2 ms RMS frame within this many dB of the loudest frame.
ONSET_DB, ONSET_HOP_S = 30.0, 0.002
FLOOR = 1e-12


def db(x: float) -> float:
    """Amplitude in dB, floored at -240."""
    return 20.0 * math.log10(max(abs(x), FLOOR))


def mono(data: bytes) -> list[float]:
    """Mono mix of an `L R` f32 file (non finite words count as 0)."""
    n = len(data) // 8
    w = struct.unpack(f"<{2 * n}f", data[: 8 * n]) if n else ()
    return [
        ((a if math.isfinite(a) else 0.0) + (b if math.isfinite(b) else 0.0)) / 2
        for a, b in zip(w[0::2], w[1::2], strict=True)
    ]


def onset_frame(x: list[float], rate: float = FRAME_RATE) -> int | None:
    """Start of the first `ONSET_HOP_S` frame within `ONSET_DB` of the loudest one."""
    hop = max(1, round(ONSET_HOP_S * rate))
    rms = [
        math.sqrt(sum(v * v for v in x[i : i + hop]) / len(x[i : i + hop]))
        for i in range(0, len(x), hop)
    ]
    top = max(rms, default=0.0)
    if top <= 0.0:
        return None
    lim = top * 10 ** (-ONSET_DB / 20)
    return next(i * hop for i, r in enumerate(rms) if r >= lim)


def bus_levels(data: bytes, rate: float = FRAME_RATE) -> dict:
    """Peak, onset and held-window levels of a bus file (`None` fields when silent)."""
    x = mono(data)
    peak = max((abs(v) for v in x), default=0.0)
    on = onset_frame(x, rate)
    out = {"frames": len(x), "peak_db": db(peak) if peak > 0 else None}
    if on is None:
        return {**out, "onset_s": None, "held_rms_db": None, "held_peak_db": None}
    end = int(on + HELD_TO_S * rate)
    seg = x[int(on + HELD_FROM_S * rate) : end]
    if len(x) < end or not seg:  # the capture ends before the window does: no held level
        return {**out, "onset_s": on / rate, "held_rms_db": None, "held_peak_db": None}
    return {
        **out,
        "onset_s": on / rate,
        "held_rms_db": db(math.sqrt(sum(v * v for v in seg) / len(seg))),
        "held_peak_db": db(max(abs(v) for v in seg)),
    }
