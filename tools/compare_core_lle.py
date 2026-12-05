"""Core-versus-LLE audio comparison: one native render against one LLE host capture.

The native core (`ns4 render-patch`, 48 kHz) and the LLE engine (`lle_golden --wav`, the DSP
frame rate 43,402.34375 Hz) render the same program and notes. This tool puts both on one time
axis and one sample rate and reports, in dB: level (peak, RMS), onset time, band energies,
spectral shape (gain removed), harmonic profile, envelope and release shape, and a null test
(difference after alignment and a least-squares gain match).

    python tools/compare_core_lle.py CORE.wav LLE.wav --core-off 0.25 --lle-on 0.0625 \
        --lle-off 0.3125 --f0 261.6256 [--json out.json]

Times are seconds of the file. A file's note-on defaults to 0. Mono mix of the two channels.
Shared convention for every level quoted in the LLE notes (lle-amp-stage.md addendum 9):
mono mix, RMS over the held window 0.0875 to 0.2375 s after the note-on or first sound,
and LLE host words `x` also stated in DAC terms (`x` plus 6.02 dB, because the DAC word is
`fix(clip(2 x))`).
Both signals are cut to the window that starts 10 ms before the later onset and ends with the
shorter file, so a different pre-roll (the LLE ARM needs about 25 ms from key to sound) does not
count as a difference. Resampling is band-limited (FFT); both signals are compared at 48 kHz.

Provenance: EMPIRICAL (measurement script). Thresholds are conventions of this tool, not
firmware values: onset = first 2 ms RMS frame within 30 dB of the file's peak frame; the band
edges are the five bands below; the null test is a first-order "same waveform?" check (tone
wheel phases make it differ even when the sound is the same, so read the spectral rows first).
"""

from __future__ import annotations

import argparse
import json
import sys
from fractions import Fraction
from pathlib import Path

import numpy as np
from wav_stats import read_wav

#: Rate both signals are compared at, Hz.
COMMON_RATE = 48000
#: Exact DSP frame rate of the LLE host buffer (`FIRMWARE_FRAME_RATE_HZ`), Hz; the WAV header
#: carries the rounded 43,402.
LLE_RATE = 43402.34375
#: Onset: first `ONSET_HOP_S` frame whose RMS is within this many dB of the loudest frame.
ONSET_DB = 30.0
ONSET_HOP_S = 0.002
PRE_ROLL_S = 0.010
FLOOR = 1e-12
#: (name, low Hz, high Hz); sub, low, mid, high, air.
BANDS = [
    ("sub", 20.0, 100.0),
    ("low", 100.0, 400.0),
    ("mid", 400.0, 2000.0),
    ("high", 2000.0, 8000.0),
    ("air", 8000.0, 16000.0),
]
SHAPE_HZ = (100.0, 8000.0)
SHAPE_FLOOR_DB = -90.0
HARMONICS = 16


def db(x: float) -> float:
    """Amplitude `x` in dB, floored at -240 dB."""
    return float(20.0 * np.log10(max(abs(x), FLOOR)))


def to_mono(x: np.ndarray) -> np.ndarray:
    """Mean of the channels of a `(frames, channels)` array."""
    return x.mean(axis=1)


def resample_fft(x: np.ndarray, rate_in: float, rate_out: int = COMMON_RATE) -> np.ndarray:
    """Band-limited resampling of `x` from `rate_in` to `rate_out` by FFT.

    `x` is zero-padded so the output length is exact (`len * rate_out / rate_in` is a whole
    number); the pad is silence, which both captures end with. Rates must give a small rational.
    """
    ratio = Fraction(rate_out) / Fraction(rate_in).limit_denominator(1 << 12)
    num, den = ratio.numerator, ratio.denominator
    n = -(-len(x) // den) * den
    padded = np.zeros(n)
    padded[: len(x)] = x
    m = n // den * num
    spec = np.fft.rfft(padded)
    out = np.zeros(m // 2 + 1, dtype=complex)
    k = min(len(spec), len(out))
    out[:k] = spec[:k]
    if m < n:  # downsampling: keep Nyquist real
        out[-1] = out[-1].real
    return np.fft.irfft(out, m) * (m / n)


def rms_frames(x: np.ndarray, rate: int, hop_s: float) -> np.ndarray:
    """RMS of consecutive `hop_s` frames of `x`."""
    h = max(1, int(round(rate * hop_s)))
    n = len(x) // h
    return np.sqrt((x[: n * h].reshape(n, h) ** 2).mean(axis=1))


def onset_s(x: np.ndarray, rate: int) -> float | None:
    """Time of the first frame within `ONSET_DB` of the loudest one; None for silence."""
    e = rms_frames(x, rate, ONSET_HOP_S)
    if len(e) == 0 or e.max() <= 0.0:
        return None
    first = int(np.argmax(e >= e.max() * 10 ** (-ONSET_DB / 20)))
    return first * ONSET_HOP_S


def level_row(x: np.ndarray) -> dict:
    """Peak and RMS of `x` in dBFS."""
    return {"peak_db": db(float(np.abs(x).max())), "rms_db": db(float(np.sqrt((x**2).mean())))}


def band_db(x: np.ndarray, rate: int) -> dict[str, float]:
    """Mean power spectrum of `x` summed into `BANDS`, dB re full scale sine power."""
    w = np.hanning(len(x))
    p = np.abs(np.fft.rfft(x * w)) ** 2 / (w**2).sum() / len(x)
    f = np.fft.rfftfreq(len(x), 1.0 / rate)
    return {
        n: 10.0 * np.log10(max(p[(f >= lo) & (f < hi)].sum() * 2, FLOOR)) for n, lo, hi in BANDS
    }


def third_octave_db(x: np.ndarray, rate: int) -> tuple[np.ndarray, np.ndarray]:
    """`(centres Hz, level dB)` of the third-octave bands inside `SHAPE_HZ`."""
    w = np.hanning(len(x))
    p = np.abs(np.fft.rfft(x * w)) ** 2
    f = np.fft.rfftfreq(len(x), 1.0 / rate)
    centres = 1000.0 * 2.0 ** (np.arange(-10, 10) / 3.0)
    centres = centres[(centres >= SHAPE_HZ[0]) & (centres <= SHAPE_HZ[1])]
    lv = [
        10.0 * np.log10(max(p[(f >= c / 2 ** (1 / 6)) & (f < c * 2 ** (1 / 6))].sum(), FLOOR))
        for c in centres
    ]
    return centres, np.array(lv)


def shape_error(a: np.ndarray, b: np.ndarray, rate: int) -> dict:
    """Level-free third-octave difference `a - b` (gain removed by the mean) inside `SHAPE_HZ`."""
    c, la = third_octave_db(a, rate)
    _, lb = third_octave_db(b, rate)
    keep = (la > la.max() + SHAPE_FLOOR_DB) & (lb > lb.max() + SHAPE_FLOOR_DB)
    if keep.sum() < 3:
        return {"mean_abs_db": None, "tilt_db_oct": None, "bands": int(keep.sum())}
    d = la[keep] - lb[keep]
    d = d - d.mean()
    slope = float(np.polyfit(np.log2(c[keep]), la[keep] - lb[keep], 1)[0])
    return {"mean_abs_db": float(np.abs(d).mean()), "tilt_db_oct": slope, "bands": int(keep.sum())}


def harmonic_db(x: np.ndarray, rate: int, f0: float, n: int = HARMONICS) -> list[float]:
    """Level in dB of the strongest bin within +-3 % of each of the first `n` harmonics of `f0`."""
    w = np.hanning(len(x))
    p = np.abs(np.fft.rfft(x * w)) * 2 / w.sum()
    f = np.fft.rfftfreq(len(x), 1.0 / rate)
    out = []
    for k in range(1, n + 1):
        sel = (f >= k * f0 * 0.97) & (f <= k * f0 * 1.03) & (f < rate / 2)
        out.append(db(float(p[sel].max())) if sel.any() else -240.0)
    return out


def best_lag(a: np.ndarray, b: np.ndarray, max_lag: int) -> tuple[int, float]:
    """Lag `l` (samples, |l| <= max_lag) maximising sum a[n] * b[n - l], and its normalised peak."""
    n = len(a) + len(b)
    nfft = 1 << (n - 1).bit_length()
    xc = np.fft.irfft(np.fft.rfft(a, nfft) * np.conj(np.fft.rfft(b, nfft)), nfft)
    cand = np.concatenate([xc[: max_lag + 1], xc[-max_lag:]]) if max_lag else xc[:1]
    lags = np.concatenate([np.arange(max_lag + 1), np.arange(-max_lag, 0)]) if max_lag else [0]
    i = int(np.argmax(cand))
    norm = float(np.sqrt((a**2).sum() * (b**2).sum()))
    return int(lags[i]), float(cand[i] / norm) if norm > 0 else 0.0


def cut(x: np.ndarray, start: int, n: int) -> np.ndarray:
    """`n` samples of `x` from index `start`; indices before the file are zeros."""
    if start >= 0:
        return x[start : start + n]
    return np.concatenate([np.zeros(-start), x])[:n]


def null_test(a: np.ndarray, b: np.ndarray) -> dict:
    """Residual of `a - g * b` after the least-squares gain `g`, in dB re `a` (0 dB = no match)."""
    nb = float((b**2).sum())
    g = float((a * b).sum() / nb) if nb > 0 else 0.0
    res = a - g * b
    na = float((a**2).sum())
    return {
        "gain_db": db(g) if g != 0 else None,
        "residual_db": float(10 * np.log10(max((res**2).sum() / na, FLOOR))) if na > 0 else None,
    }


def envelope_row(x: np.ndarray, rate: int, t0: float, off: float | None) -> dict:
    """100 ms RMS blocks in dB; levels 0 to 0.3 s after note-off `off` re the block before."""
    hop = 0.1
    e = rms_frames(x, rate, hop)
    row: dict = {"blocks_db": [db(float(v)) for v in e]}
    if off is not None:
        i = int((off - t0) / hop)
        if 0 < i < len(e):
            base = e[i - 1]
            row["release_db_after_off"] = {
                f"{k * hop:.1f}s": db(float(e[i + k] / base))
                for k in range(0, 4)
                if i + k < len(e) and base > 0
            }
    return row


def compare(
    core: np.ndarray,
    lle: np.ndarray,
    lle_rate: float = LLE_RATE,
    core_on: float = 0.0,
    lle_on: float = 0.0,
    core_off: float | None = None,
    lle_off: float | None = None,
    core_rate: int = COMMON_RATE,
    f0: float | None = None,
) -> dict:
    """The comparison of two mono signals; see the module docstring. Returns a JSON-ready dict."""
    if core_rate != COMMON_RATE:
        core = resample_fft(core, core_rate)
    lle = resample_fft(lle, lle_rate)
    r = COMMON_RATE
    oc, ol = onset_s(core, r), onset_s(lle, r)
    rep: dict = {
        "rate_hz": r,
        "core": {
            **level_row(core),
            "onset_s": oc,
            "latency_ms": None if oc is None else (oc - core_on) * 1e3,
        },
        "lle": {
            **level_row(lle),
            "onset_s": ol,
            "latency_ms": None if ol is None else (ol - lle_on) * 1e3,
        },
    }
    if oc is None or ol is None:
        rep["error"] = "a signal is silent: nothing to compare"
        return rep
    rep["level_diff_db"] = {k: rep["lle"][k] - rep["core"][k] for k in ("peak_db", "rms_db")}
    # cut each file so its onset sits PRE_ROLL_S after the window start (zeros before the file)
    ic = int(round((oc - PRE_ROLL_S) * r))
    il = int(round((ol - PRE_ROLL_S) * r))
    n = min(len(core) - ic, len(lle) - il)
    a, b = cut(core, ic, n), cut(lle, il, n)
    rep["window_s"] = n / r
    rep["window_start_s"] = {"core": ic / r, "lle": il / r}  # negative: zeros were prepended
    lag, peak = best_lag(a, b, int(0.003 * r))
    rep["waveform_lag"] = {"samples": lag, "ms": lag / r * 1e3, "norm_peak": peak}
    b_al = np.roll(b, lag)
    rep["null"] = null_test(a, b_al)
    ba, bb = band_db(a, r), band_db(b, r)
    rep["bands_db"] = {k: {"core": ba[k], "lle": bb[k], "diff": bb[k] - ba[k]} for k in ba}
    rep["shape"] = shape_error(b, a, r)
    ea, eb = rms_frames(a, r, 0.01), rms_frames(b, r, 0.01)
    m = min(len(ea), len(eb))
    both = (ea[:m] > 0) & (eb[:m] > 0)
    if both.sum() > 3:
        la, lb = 20 * np.log10(ea[:m][both]), 20 * np.log10(eb[:m][both])
        rep["envelope"] = {
            "corr": float(np.corrcoef(la, lb)[0, 1]) if la.std() > 0 and lb.std() > 0 else None,
            "mean_abs_db_gain_removed": float(np.abs((lb - lb.mean()) - (la - la.mean())).mean()),
        }
    if core_off is not None and lle_off is not None:
        held = int(min(core_off - ic / r, lle_off - il / r) * r)
        if held > int(0.05 * r):
            sa, sb = a[:held], b[:held]
            rep["held"] = {
                "seconds": held / r,
                "core_rms_db": level_row(sa)["rms_db"],
                "lle_rms_db": level_row(sb)["rms_db"],
                "diff_rms_db": level_row(sb)["rms_db"] - level_row(sa)["rms_db"],
                "bands_diff_db": {k: v - band_db(sa, r)[k] for k, v in band_db(sb, r).items()},
            }
    rep["release"] = {
        "core": envelope_row(core, r, 0.0, core_off),
        "lle": envelope_row(lle, r, 0.0, lle_off),
    }
    if f0:
        hc, hl = harmonic_db(a, r, f0), harmonic_db(b, r, f0)
        top = max(hc[0], hl[0])
        rep["harmonics_db"] = [
            {"k": k + 1, "core": hc[k], "lle": hl[k], "diff": hl[k] - hc[k]}
            for k in range(HARMONICS)
            if max(hc[k], hl[k]) > top - 80
        ]
    return rep


def render(rep: dict) -> str:
    """Plain text summary of `compare` output."""
    L = [f"compared at {rep['rate_hz']} Hz"]
    for k in ("core", "lle"):
        d = rep[k]
        lat = (
            "silent"
            if d["onset_s"] is None
            else f"onset {d['onset_s'] * 1e3:.1f} ms, key-to-sound {d['latency_ms']:.1f} ms"
        )
        L.append(f"{k:5} peak {d['peak_db']:.1f} dBFS  rms {d['rms_db']:.1f} dBFS  {lat}")
    if "error" in rep:
        return "\n".join(L + [rep["error"]])
    d = rep["level_diff_db"]
    L.append(
        f"lle - core: peak {d['peak_db']:+.1f} dB, rms {d['rms_db']:+.1f} dB over the whole file"
    )
    L.append(
        f"window {rep['window_s']:.3f} s, waveform lag {rep['waveform_lag']['ms']:+.2f} ms "
        f"(norm peak {rep['waveform_lag']['norm_peak']:.2f})"
    )
    L.append("band       core     lle    diff (dB, 10log10 power)")
    for k, v in rep["bands_db"].items():
        L.append(f"{k:5} {v['core']:9.1f} {v['lle']:7.1f} {v['diff']:+7.1f}")
    s = rep["shape"]
    if s["mean_abs_db"] is not None:
        L.append(
            f"shape (gain removed, {s['bands']} third-octave bands 100 Hz-8 kHz): "
            f"mean |d| {s['mean_abs_db']:.1f} dB, tilt {s['tilt_db_oct']:+.1f} dB/oct"
        )
    if "held" in rep:
        h = rep["held"]
        L.append(
            f"held ({h['seconds']:.3f} s before key-off): core {h['core_rms_db']:.1f} "
            f"lle {h['lle_rms_db']:.1f} dBFS rms, diff {h['diff_rms_db']:+.1f} dB; bands "
            + " ".join(f"{k} {v:+.1f}" for k, v in h["bands_diff_db"].items())
        )
    n = rep["null"]
    L.append(
        f"null: gain {n['gain_db']:+.1f} dB, "
        f"residual {n['residual_db']:.1f} dB re core (0 = no match)"
    )
    if "envelope" in rep:
        e = rep["envelope"]
        L.append(
            f"envelope (10 ms RMS dB): corr {e['corr']}, "
            f"mean |d| {e['mean_abs_db_gain_removed']:.1f} dB"
        )
    for h in rep.get("harmonics_db", []):
        L.append(
            f"harm {h['k']:2}: core {h['core']:7.1f} lle {h['lle']:7.1f} diff {h['diff']:+6.1f}"
        )
    return "\n".join(L)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("core", type=Path)
    ap.add_argument("lle", type=Path)
    ap.add_argument(
        "--lle-rate", type=float, default=LLE_RATE, help="true rate of the LLE capture, Hz"
    )
    ap.add_argument("--core-on", type=float, default=0.0)
    ap.add_argument("--lle-on", type=float, default=0.0)
    ap.add_argument("--core-off", type=float)
    ap.add_argument("--lle-off", type=float)
    ap.add_argument("--f0", type=float, help="fundamental of the note, Hz: adds the harmonic table")
    ap.add_argument("--json", type=Path)
    ns = ap.parse_args(argv)
    core, cr = read_wav(ns.core.read_bytes())
    lle, _ = read_wav(ns.lle.read_bytes())
    rep = compare(
        to_mono(core),
        to_mono(lle),
        ns.lle_rate,
        ns.core_on,
        ns.lle_on,
        ns.core_off,
        ns.lle_off,
        cr,
        ns.f0,
    )
    print(render(rep))
    if ns.json:
        ns.json.write_text(json.dumps(rep, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
