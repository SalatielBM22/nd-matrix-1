"""Tests for tools/template_transcribe.py (template NNLS transcription)."""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import template_transcribe as tt  # noqa: E402

SR = 22050
WEIGHTS = (1.0, 0.6, 0.35, 0.2)  # fundamental plus three harmonics


def tone(midi: int, seconds: float) -> np.ndarray:
    f0 = 440.0 * 2 ** ((midi - 69) / 12)
    t = np.arange(int(seconds * SR)) / SR
    return sum(a * np.sin(2 * np.pi * f0 * (k + 1) * t) for k, a in enumerate(WEIGHTS))


def render(events: list[dict], total_s: float) -> np.ndarray:
    x = np.zeros(int(total_s * SR))
    for e in events:
        a, b = int(e["onset_s"] * SR), int(e["offset_s"] * SR)
        x[a:b] += tone(e["midi"], e["offset_s"] - e["onset_s"])
    return x


@pytest.fixture(scope="module")
def templates() -> np.ndarray:
    ev = tt.template_events(48, 72)
    x = render(ev, ev[-1]["offset_s"] + 0.5)
    return tt.build_templates(x, SR, ev)


def test_template_events_spacing_and_range():
    ev = tt.template_events(60, 62, note_s=1.0, gap_s=0.5)
    assert [e["midi"] for e in ev] == [60, 61, 62]
    assert ev[0]["onset_s"] == 0.5 and ev[1]["onset_s"] == 2.0 and ev[2]["offset_s"] == 4.5


def test_spectrogram_peaks_at_the_tone_frequency():
    mag, freqs = tt.spectrogram(tone(69, 1.0), SR)
    assert abs(freqs[int(np.argmax(mag[:, 10]))] - 440.0) < 12.0
    assert freqs.max() <= tt.FMAX
    with pytest.raises(ValueError):
        tt.spectrogram(np.zeros(100), SR)


def test_templates_are_unit_norm_columns_in_event_order(templates):
    assert templates.shape[1] == 25
    assert np.allclose(np.linalg.norm(templates, axis=0), 1.0)
    # the neighbouring semitones are different templates, the same key is its own best match
    gram = templates.T @ templates
    assert np.argmax(gram[12]) == 12 and gram[12, 13] < 0.999


def test_activations_pick_the_two_keys_of_a_dyad(templates):
    mag, _ = tt.spectrogram(
        render(
            [{"midi": 60, "onset_s": 0, "offset_s": 2}, {"midi": 67, "onset_s": 0, "offset_s": 2}],
            2.0,
        ),
        SR,
    )
    h = tt.activations(mag, templates)
    mean = h.mean(axis=1)
    assert set(np.argsort(mean)[-2:]) == {60 - 48, 67 - 48}
    assert np.all(h >= 0)


def test_notes_from_activations_places_onset_with_the_bias_removed():
    h = np.zeros((3, 400))
    h[1, 100:200] = 1.0
    ev = tt.notes_from_activations(h, SR, lo=50)
    dt = tt.HOP / SR
    assert [e["midi"] for e in ev] == [51]
    bias = tt.ONSET_BIAS_WINDOWS * tt.NFFT / SR
    assert ev[0]["onset_s"] == pytest.approx(100 * dt + bias, abs=0.01)
    assert ev[0]["offset_s"] == pytest.approx(200 * dt + bias, abs=0.01)


def test_short_fragments_go_and_dropouts_merge():
    h = np.zeros((2, 600))
    h[0, 100:104] = 1.0  # 4 frames: under MIN_NOTE_S, after the median filter gone or short
    h[1, 100:200] = 1.0
    h[1, 203:300] = 1.0  # 3-frame dropout, under MERGE_GAP_S
    ev = tt.notes_from_activations(h, SR, lo=60)
    assert [e["midi"] for e in ev] == [61]
    assert ev[0]["offset_s"] - ev[0]["onset_s"] > 150 * tt.HOP / SR


def test_end_to_end_recovers_a_melody_with_overlap(templates):
    truth = [
        {"midi": 55, "onset_s": 0.5, "offset_s": 2.5},
        {"midi": 60, "onset_s": 1.5, "offset_s": 3.0},
        {"midi": 64, "onset_s": 3.5, "offset_s": 4.5},
        {"midi": 67, "onset_s": 3.5, "offset_s": 5.0},
    ]
    doc = tt.transcribe(render(truth, 6.0), SR, templates, lo=48)
    hits = sum(
        any(
            e["midi"] == t["midi"] and abs(e["onset_s"] - t["onset_s"]) < 0.1 for e in doc["events"]
        )
        for t in truth
    )
    assert hits == 4 and doc["source"] == "template-nnls"
    assert len(doc["events"]) <= 6  # a few ghost notes at most, not a flood


def test_templates_roundtrip(tmp_path, templates):
    p = tmp_path / "t.npz"
    tt.save_templates(p, templates, lo=48)
    w, lo = tt.load_templates(p)
    assert lo == 48 and np.array_equal(w, templates)
