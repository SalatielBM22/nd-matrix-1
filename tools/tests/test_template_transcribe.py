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


def test_config_defaults_are_the_organ_values_and_synth_is_wider():
    assert tt.ORGAN.rel == tt.REL_THRESHOLD and tt.ORGAN.fmax == tt.FMAX and tt.ORGAN.nuisance == 0
    assert tt.SYNTH.lo < tt.ORGAN.lo and tt.SYNTH.hi > tt.ORGAN.hi and tt.SYNTH.nuisance == 2
    assert tt.PRESETS == {"organ": tt.ORGAN, "synth": tt.SYNTH}


def test_resample_keeps_the_tone_frequency_and_length():
    x = tone(69, 2.0)
    y = tt.resample(x, SR, 16000)
    assert len(y) == 32000
    assert tt.resample(x, SR, SR) is x
    mag, freqs = tt.spectrogram(y, 16000)
    assert abs(freqs[int(np.argmax(mag[:, 10]))] - 440.0) < 12.0


def test_whiten_flattens_a_tilted_spectrum_and_compress_lowers_the_peak_ratio():
    mag = np.outer(np.linspace(10.0, 1.0, 200), np.ones(4))
    mag[50] *= 5
    flat = tt.prepare(mag, tt.Config(whiten=20))
    assert flat[50, 0] / flat[150, 0] > 1.0  # the peak survives
    assert abs(flat[100, 0] - flat[150, 0]) < abs(mag[100, 0] - mag[150, 0])
    squeezed = tt.prepare(mag, tt.Config(compress=0.5))
    assert squeezed[50, 0] / squeezed[150, 0] < mag[50, 0] / mag[150, 0]


def test_nuisance_columns_are_unit_norm_and_not_notes():
    freqs = np.linspace(0, 6000, 256)
    cols = tt.nuisance_columns(freqs, 2)
    assert cols.shape == (256, 2) and np.allclose(np.linalg.norm(cols, axis=0), 1.0)
    cfg = tt.Config(lo=48, hi=72, nuisance=2)
    ev = tt.template_events(48, 72)
    w = tt.build_templates(render(ev, ev[-1]["offset_s"] + 0.5), SR, ev, cfg=cfg)
    assert w.shape[1] == 25 + 2
    noise = np.random.default_rng(0).normal(0, 0.3, 4 * SR)
    doc = tt.transcribe(
        noise + render([{"midi": 60, "onset_s": 0.5, "offset_s": 3.0}], 4.0), SR, w, 48, cfg
    )
    assert {e["midi"] for e in doc["events"]} <= {60, 72}  # noise does not become notes
    assert any(e["midi"] == 60 for e in doc["events"])


def test_body_window_limits_the_template_to_the_attack():
    ev = tt.template_events(60, 60)
    x = render(ev, ev[-1]["offset_s"] + 0.5)
    x[int((ev[0]["onset_s"] + 0.6) * SR) :] *= 0.0  # the note dies after 0.6 s
    full = tt.build_templates(x, SR, ev, settle_s=0.05)
    short = tt.build_templates(x, SR, ev, settle_s=0.05, cfg=tt.Config(body_s=0.4))
    assert np.allclose(np.linalg.norm(short, axis=0), 1.0)
    assert float(full[:, 0] @ short[:, 0]) > 0.99  # same timbre, window only changes the mean


def test_templates_roundtrip_keeps_config_and_rate(tmp_path, templates):
    p = tmp_path / "t.npz"
    cfg = tt.Config(lo=48, compress=0.7, nuisance=2)
    tt.save_templates(p, templates, lo=48, cfg=cfg, sr=SR)
    assert tt.load_config(p) == cfg and tt.load_rate(p) == SR
    old = tmp_path / "old.npz"
    np.savez(old, w=templates, lo=48)
    assert tt.load_config(old) == tt.ORGAN and tt.load_rate(old) == 48000


def test_resample_lets_a_44k_clip_use_48k_templates():
    ev = tt.template_events(48, 72)
    w = tt.build_templates(render(ev, ev[-1]["offset_s"] + 0.5), SR, ev)
    sr44 = 44100
    t = np.arange(3 * sr44) / sr44
    x = sum(a * np.sin(2 * np.pi * 261.63 * (k + 1) * t) for k, a in enumerate(WEIGHTS))
    doc = tt.transcribe(tt.resample(x, sr44, SR), SR, w, 48)
    assert any(e["midi"] == 60 for e in doc["events"])
