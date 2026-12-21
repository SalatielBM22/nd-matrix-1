import audio_notes as an
import key_rules as kr
import pytest

EVENTS = [an.NoteEvent(60, 1.0, 1.5, 4.0), an.NoteEvent(72, 2.0, 2.5, 1.0)]


def test_default_config_is_the_shipped_onset_rule():
    c = kr.DEFAULT
    assert (c.pad_s, c.neighbor, c.taper, c.audio_weight, c.product, c.threshold) == (
        0.3, 1.0, False, 0.0, False, 0.30,
    )  # fmt: skip


def test_weighted_support_weights_neighbours_and_tapers_in_time():
    times = [0.8, 1.0, 1.2]
    cands = [{61}, {60}, set()]
    one = EVENTS[:1]
    assert kr.weighted_support(one, times, cands, 0.3, 1.0, False) == [pytest.approx(2 / 3)]
    assert kr.weighted_support(one, times, cands, 0.3, 0.5, False) == [pytest.approx(0.5)]
    # triangular weights 1/3, 1, 1/3: the centre frame counts most
    (s,) = kr.weighted_support(one, times, cands, 0.3, 0.0, True)
    assert s == pytest.approx(1.0 / (1 + 2 / 3))
    assert kr.weighted_support(one, [], [], 0.3, 1.0, False) == [0.0]


def test_strength_rank_is_a_percentile_within_the_clip():
    assert kr.strength_rank(EVENTS) == [1.0, 0.5]


def test_confirm_mixes_audio_confidence_with_video_support():
    video, audio = [0.2, 0.8], [1.0, 0.25]
    assert kr.confirm(kr.DEFAULT, video, audio) == [False, True]
    mix = kr.Config(audio_weight=0.5, threshold=0.55)
    assert kr.confirm(mix, video, audio) == [True, False]
    prod = kr.Config(product=True, threshold=0.2)
    assert kr.confirm(prod, video, audio) == [True, True]
