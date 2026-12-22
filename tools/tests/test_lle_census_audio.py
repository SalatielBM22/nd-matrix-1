"""Unit tests for tools/lle_census_audio.py (synthetic signals)."""

from __future__ import annotations

import struct

import lle_census_audio as au
import lle_full_census as fc
import numpy as np
import pytest

FRAMES = au.frame_of_tick(fc.TICKS)


def tone(freq: float = 1000.0, gain: float = 0.1, side: float = 0.0) -> np.ndarray:
    t = np.arange(FRAMES) / au.RATE
    left = gain * np.sin(2 * np.pi * freq * t)
    left[au.frame_of_tick(fc.NOTE_OFF) :] *= 0.01
    return np.stack([left, left * (1.0 - side)], axis=1)


def write_wav(path, x: np.ndarray, fmt: int = 3) -> None:
    data = x.astype("<f4").tobytes()
    head = struct.pack("<HHIIHH", fmt, 2, round(au.RATE), round(au.RATE) * 8, 8, 32)
    body = b"WAVE" + b"fmt " + struct.pack("<I", 16) + head
    body += b"data" + struct.pack("<I", len(data)) + data
    path.write_bytes(b"RIFF" + struct.pack("<I", len(body)) + body)


def test_read_wav_returns_the_frames(tmp_path) -> None:
    x = tone()[:100]
    write_wav(tmp_path / "a.wav", x)
    np.testing.assert_allclose(au.read_wav(tmp_path / "a.wav"), x, atol=1e-6)
    write_wav(tmp_path / "b.wav", x, fmt=1)
    with pytest.raises(ValueError):
        au.read_wav(tmp_path / "b.wav")
    (tmp_path / "c.wav").write_bytes(b"nothing here at all")
    with pytest.raises(ValueError):
        au.read_wav(tmp_path / "c.wav")


def test_a_tone_has_its_level_tail_band_and_no_width() -> None:
    m = au.measure(tone())
    assert m["level"] == pytest.approx(20 * np.log10(0.1 / np.sqrt(2)), abs=0.05)
    assert m["tail"] == pytest.approx(-40.0, abs=0.1)
    assert m["width"] == au.WIDTH_FLOOR_DB
    assert au.CENTRES[int(np.argmax(m["bands"]))] == pytest.approx(1000.0)
    assert au.measure(tone(side=0.5))["width"] > -20.0
    assert au.silent(au.measure(tone(gain=0.0)))
    with pytest.raises(ValueError):
        au.measure(tone()[:100])


def test_a_gain_is_a_level_gap_and_no_colour() -> None:
    gap = au.compare(au.measure(tone(gain=0.2)), au.measure(tone()))
    assert gap["level"] == pytest.approx(6.02, abs=0.01)
    assert gap["colour"] == pytest.approx(0.0, abs=0.01)
    assert gap["tail"] == pytest.approx(0.0, abs=0.01)


def test_an_added_octave_shows_in_its_region() -> None:
    bright = tone() + tone(freq=4000.0, gain=0.03)
    gap = au.compare(au.measure(bright), au.measure(tone()))
    assert gap["high"] > 20.0
    assert gap["colour"] > 1.0
    assert abs(gap["mid"]) < 1.0


def test_the_effect_share_cancels_the_scale_of_each_side() -> None:
    dry = au.measure(tone())
    share = au.effect_share(dry, dry, au.measure(tone(gain=0.5)), au.measure(tone(gain=0.5)))
    assert all(v == pytest.approx(0.0, abs=1e-6) for v in share.values())
    louder = au.effect_share(au.measure(tone(gain=0.2)), dry, dry, dry)
    assert louder["level"] == pytest.approx(6.02, abs=0.01)


def test_a_source_that_stops_at_the_note_off_leaves_the_wet_tail_to_the_effects() -> None:
    base = au.measure(tone())
    stopped = [dict(base, tail=-80.0), dict(base, tail=-50.0)]
    wet = [dict(base, tail=-21.0), dict(base, tail=-30.0)]
    share = au.effect_share(wet[0], stopped[0], wet[1], stopped[1])
    assert share["tail"] == pytest.approx(9.0)
    ringing = dict(base, tail=-6.0)
    share = au.effect_share(wet[0], ringing, wet[1], ringing)
    assert share["tail"] == pytest.approx(9.0)
    share = au.effect_share(wet[0], dict(base, tail=-6.0), wet[1], dict(base, tail=-16.0))
    assert share["tail"] == pytest.approx(-1.0)


def test_two_near_mono_renders_have_no_width_gap() -> None:
    faint = au.measure(tone(side=0.01))  # side/mid -40 dB
    fainter = au.measure(tone(side=0.001))  # -60 dB
    assert au.compare(faint, fainter)["width"] == 0.0


def test_colour_below_9_khz_leaves_the_top_band_out() -> None:
    gap = au.compare(au.measure(tone() + tone(freq=12_000.0, gain=0.03)), au.measure(tone()))
    assert gap["colour"] > 1.0
    assert gap["colour9"] < gap["colour"] / 3.0  # the rest is window leakage
