"""Level, spectrum and pitch measures of a hardware video window against a native render.

Used by ``organ_piano_video_level.py``. Every signal is ``(n, 2)`` float samples at ``sr``.
Provenance: EMPIRICAL (measurement code; the thresholds below are choices, tagged ASSUMED).
"""

from __future__ import annotations

from typing import Sequence

import numpy as np

BAND_HZ = (40.0, 8000.0)  # ASSUMED: inside what the Opus upload keeps, above rumble
FRAME_S, HOP_S = 0.05, 0.025
ACTIVE_DB = 30.0  # ASSUMED: a frame counts when both signals are within 30 dB of their own peak
BLOCK_S = 1.0  # ASSUMED bootstrap block: about one chord and one slow-rotor period
THIRD_OCTAVES = tuple(100.0 * 2 ** (i / 3) for i in range(19))  # 100 Hz .. 6.4 kHz
PITCH_FFT, PITCH_HOP = 8192, 2048  # ASSUMED: 5.9 Hz bins at 48 kHz, semitones apart above 100 Hz
PITCH_RANGE_HZ = (65.0, 4000.0)


def bandpass(x: np.ndarray, sr: int, band: tuple[float, float] = BAND_HZ) -> np.ndarray:
    """Zero-phase brick-wall band limit."""
    spec = np.fft.rfft(x, axis=0)
    f = np.fft.rfftfreq(len(x), 1.0 / sr)
    spec[(f < band[0]) | (f > band[1])] = 0.0
    return np.fft.irfft(spec, n=len(x), axis=0)


def frame_power(x: np.ndarray, sr: int) -> np.ndarray:
    """Mean power over both channels of each ``FRAME_S`` frame."""
    n, hop = int(FRAME_S * sr), int(HOP_S * sr)
    p = (x**2).mean(axis=1)
    c = np.concatenate([[0.0], np.cumsum(p)])
    starts = np.arange(0, len(p) - n + 1, hop)
    return (c[starts + n] - c[starts]) / n


def db(power: np.ndarray | float) -> np.ndarray | float:
    return 10.0 * np.log10(np.maximum(power, 1e-20))


def keep_mask(n_frames: int, spans: Sequence[Sequence[float]], t0: float) -> np.ndarray:
    """False for every frame that touches an excluded span (times in video seconds)."""
    start = t0 + np.arange(n_frames) * HOP_S
    keep = np.ones(n_frames, dtype=bool)
    for a, b in spans:
        keep &= ~((start < b) & (start + FRAME_S > a))
    return keep


def level_delta(
    video: np.ndarray,
    native: np.ndarray,
    sr: int,
    t0: float,
    exclude: Sequence[Sequence[float]] = (),
    seed: int = 0,
) -> dict[str, float]:
    """Video minus native level (dB) of two equally long windows.

    ``delta_db`` is the energy ratio of the kept frames, ``median_db`` and the quartiles are over
    the per-frame differences of the frames where both sound, ``ci_lo`` / ``ci_hi`` the 95 %
    interval of ``delta_db`` from a bootstrap over ``BLOCK_S`` blocks.
    """
    pv = frame_power(bandpass(video, sr), sr)
    pn = frame_power(bandpass(native, sr), sr)
    keep = keep_mask(len(pv), exclude, t0)
    active = keep & (db(pv) > db(pv[keep].max()) - ACTIVE_DB)
    active &= db(pn) > db(pn[keep].max()) - ACTIVE_DB
    frame = db(pv[active]) - db(pn[active])
    block = (np.arange(len(pv)) * HOP_S / BLOCK_S).astype(int)
    ids = np.unique(block[keep])
    ev = np.array([pv[keep & (block == i)].sum() for i in ids])
    en = np.array([pn[keep & (block == i)].sum() for i in ids])
    pick = np.random.default_rng(seed).integers(0, len(ids), (2000, len(ids)))
    boot = db(ev[pick].sum(axis=1)) - db(en[pick].sum(axis=1))
    out = {
        "delta_db": db(pv[keep].sum()) - db(pn[keep].sum()),
        "median_db": np.median(frame),
        "p25_db": np.percentile(frame, 25),
        "p75_db": np.percentile(frame, 75),
        "ci_lo_db": np.percentile(boot, 2.5),
        "ci_hi_db": np.percentile(boot, 97.5),
        "video_dbfs": db(pv[keep].mean()),
        "native_dbfs": db(pn[keep].mean()),
        "frames": int(active.sum()),
    }
    return {k: v if k == "frames" else round(float(v), 2) for k, v in out.items()}


def third_octave_shape(x: np.ndarray, sr: int) -> np.ndarray:
    """Third-octave levels relative to their sum (level independent)."""
    power = (np.abs(np.fft.rfft(x, axis=0)) ** 2).sum(axis=1)
    f = np.fft.rfftfreq(len(x), 1.0 / sr)
    half = 2 ** (1 / 6)
    bands = np.array([power[(f >= c / half) & (f < c * half)].sum() for c in THIRD_OCTAVES])
    return db(bands) - db(bands.sum())


def shape_distance(video: np.ndarray, native: np.ndarray, sr: int) -> float:
    """Mean absolute third-octave difference of the spectral shapes (dB)."""
    a, b = third_octave_shape(video, sr), third_octave_shape(native, sr)
    return round(float(np.mean(np.abs(a - b))), 2)


def crest_db(x: np.ndarray) -> float:
    return round(float(20 * np.log10(np.abs(x).max() / np.sqrt(np.mean(x**2)))), 1)


def semitone_frames(x: np.ndarray, sr: int) -> np.ndarray:
    """``(frames, semitones)`` magnitude of the mono mix, one column per tempered pitch."""
    mono = x.mean(axis=1)
    starts = np.arange(0, len(mono) - PITCH_FFT + 1, PITCH_HOP)
    window = np.hanning(PITCH_FFT)
    power = np.abs(np.fft.rfft([mono[s : s + PITCH_FFT] * window for s in starts], axis=1)) ** 2
    f = np.fft.rfftfreq(PITCH_FFT, 1.0 / sr)
    use = (f >= PITCH_RANGE_HZ[0]) & (f <= PITCH_RANGE_HZ[1])
    pitch = np.round(69 + 12 * np.log2(f[use] / 440.0)).astype(int)
    columns = [power[:, use][:, pitch == p].sum(axis=1) for p in np.unique(pitch)]
    return np.sqrt(np.stack(columns, axis=1))


def pitch_match(video: np.ndarray, native: np.ndarray, sr: int) -> float:
    """Mean cosine similarity of the per-frame semitone spectra, over the sounding video frames.

    A check of the note list against the audio: a render of the right keys scores higher than a
    render of the same keys transposed.
    """
    a, b = semitone_frames(video, sr), semitone_frames(native, sr)
    energy = (a**2).sum(axis=1)
    active = db(energy) > db(energy.max()) - ACTIVE_DB
    norm = np.linalg.norm(a[active], axis=1) * np.linalg.norm(b[active], axis=1)
    sim = (a[active] * b[active]).sum(axis=1) / np.maximum(norm, 1e-20)
    return round(float(sim.mean()), 3)
