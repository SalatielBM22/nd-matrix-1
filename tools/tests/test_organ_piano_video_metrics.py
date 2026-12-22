"""Synthetic-signal tests of the organ-against-piano measures."""

import numpy as np
import organ_piano_video_metrics as m

SR = 48_000


def tone(freq: float, seconds: float = 1.0, amp: float = 0.5) -> np.ndarray:
    t = np.arange(int(seconds * SR)) / SR
    return np.repeat((amp * np.sin(2 * np.pi * freq * t))[:, None], 2, axis=1)


def test_db_of_unit_power_is_zero():
    assert m.db(1.0) == 0.0


def test_bandpass_keeps_the_band_and_removes_the_rest():
    out = m.bandpass(tone(1000.0) + tone(12_000.0), SR)
    assert np.abs(out - tone(1000.0)).max() < 1e-6


def test_frame_power_is_the_mean_square_of_each_frame():
    power = m.frame_power(np.full((SR, 2), 0.5), SR)
    assert np.allclose(power, 0.25)
    assert len(power) == 39  # 50 ms frames, 25 ms hop


def test_keep_mask_drops_every_frame_that_touches_a_span():
    keep = m.keep_mask(8, [[10.11, 10.12]], t0=10.0)
    assert list(keep) == [True, True, True, False, False, True, True, True]


def test_level_delta_reads_a_scaled_copy():
    video = tone(440.0, 4.0)
    row = m.level_delta(video, video * 0.5, SR, t0=0.0)
    for key in ("delta_db", "median_db", "ci_lo_db", "ci_hi_db"):
        assert row[key] == 6.02
    assert row["frames"] > 100


def test_level_delta_ignores_an_excluded_span():
    video = tone(440.0, 4.0)
    native = video * 0.5
    video[SR : 2 * SR] *= 10.0
    row = m.level_delta(video, native, SR, t0=20.0, exclude=[[20.9, 22.1]])
    assert abs(row["delta_db"] - 6.02) < 0.05


def test_shape_distance_does_not_see_level():
    noise = np.random.default_rng(1).normal(size=(SR, 2))
    assert m.shape_distance(noise, noise * 0.01, SR) == 0.0
    assert m.shape_distance(noise, m.bandpass(noise, SR, (40.0, 1000.0)), SR) > 3.0


def test_crest_of_a_square_wave_is_zero():
    assert m.crest_db(np.sign(tone(100.0))[1:]) == 0.0


def test_semitone_frames_put_a_tone_in_one_column():
    frames = m.semitone_frames(tone(440.0) + tone(261.63, amp=1e-3), SR)
    loud = frames.mean(axis=0)
    assert loud.max() > 20 * np.sort(loud)[-4]  # the peak and its neighbours only


def test_pitch_match_prefers_the_right_pitch():
    video = tone(440.0)
    assert m.pitch_match(video, video * 0.1, SR) == 1.0
    assert m.pitch_match(video, tone(466.16), SR) < 0.5
