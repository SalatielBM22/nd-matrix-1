import math
import re
import struct
from pathlib import Path
from types import SimpleNamespace

import arm_control_laws as cl


def word(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def test_swell_word_is_the_boot_word_and_full_scale_at_the_top():
    assert word(cl.swell_word(100)) == 0x3F1EB100
    assert cl.swell_word(0) == 0.0
    assert cl.swell_word(127) == 0x7FFFFF / 8388608.0
    words = {v: word(cl.swell_word(v)) for v in range(128)}
    assert cl.swell_misses(words) == []
    words[64] += 1
    assert cl.swell_misses(words) == [64]


def test_volume_taper_is_geometric_between_the_knots():
    assert cl.volume_taper(0) == 0.0
    assert cl.volume_taper(127) == 1.0
    assert cl.volume_taper(200) == 1.0
    step = cl.volume_taper(34) / cl.volume_taper(33)
    assert math.isclose(step, cl.volume_taper(48) / cl.volume_taper(47))
    words = {v: word(cl.volume_taper(v)) for v in range(128)}
    assert cl.volume_error_db(words) < cl.VOLUME_TOLERANCE_DB
    words[0] = word(0.5)
    assert cl.volume_error_db(words) == math.inf
    for bad in (math.nan, math.inf):
        assert cl.volume_error_db({64: word(bad)}) == math.inf
        assert cl.volume_error_db({0: word(bad)}) == math.inf


def test_volume_knots_are_the_ones_the_engine_uses():
    rust = Path(__file__).parents[2] / "crates/nord-core/src/engine/control_laws.rs"
    src = rust.read_text(encoding="utf-8")

    def array(name: str) -> list[float]:
        body = re.search(name + r": \[\w+; 9\] = \[(.*?)\];", src, re.S).group(1)
        return [float(x.replace("_", "")) for x in body.split(",") if x.strip()]

    at, gain = zip(*cl.TAPER_KNOTS)
    assert array("TAPER_KNOT_AT") == list(at)
    assert array("TAPER_KNOT_GAIN") == list(gain)


def test_bend_cents_floor_toward_minus_infinity():
    assert [cl.bend_cents(v) for v in (0, 256, 8191, 8192, 8193, 16383)] == [
        -200,
        -194,
        -1,
        0,
        0,
        199,
    ]
    assert cl.bend_values()[0] == cl.BEND_CENTRE
    words = {v: round(2**30 * 2 ** (cl.bend_cents(v) / 1200)) for v in cl.bend_values()}
    assert cl.bend_error_cents(words) < cl.BEND_TOLERANCE_CENTS


class FakeRig:
    """Answers each CC / bend with the law's own word, silent for an unchanged step."""

    def __init__(self):
        self.pending: list = []
        self.cents = 0

    def send(self, data: bytes) -> None:
        status, a, b = data
        if status == 0xB0:
            x = cl.swell_word(b) if a == cl.CC_SWELL else cl.volume_taper(b)
            dm = cl.SWELL_DM if a == cl.CC_SWELL else cl.VOLUME_DM
            self.pending = [(0, SimpleNamespace(dm_word=dm, word2=word(x)))]
            return
        cents = cl.bend_cents(a | (b << 7)) if status == 0xE0 else 0
        if status == 0xE0 and cents == self.cents:
            return
        self.cents = cents
        step = round(2**30 * 2 ** (cents / 1200))
        self.pending = [(0, SimpleNamespace(dm_word=cl.STEP_DM, word2=step))]

    def tick(self, _count: int) -> list:
        out, self.pending = self.pending, []
        return out


def test_sweeps_collect_one_word_per_value():
    swell = cl.sweep_cc(FakeRig(), cl.CC_SWELL, cl.SWELL_DM)
    assert len(swell) == 128
    assert cl.swell_misses(swell) == []
    volume = cl.sweep_cc(FakeRig(), cl.CC_VOLUME, cl.VOLUME_DM)
    assert cl.volume_error_db(volume) < cl.VOLUME_TOLERANCE_DB
    bend = cl.sweep_bend(FakeRig())
    assert set(bend) == set(cl.bend_values())
    assert cl.bend_error_cents(bend) < cl.BEND_TOLERANCE_CENTS
