#!/usr/bin/env python3
"""Note transcription with the emulator's own voice as the dictionary (organ and synth clips).

A piano transcriber hears the sounding pitch of an organ (a 16' drawbar is an octave below the key)
and re-triggers held keys under a Leslie. Here the emulator renders one note per key with the
clip's own program; the mean magnitude spectrum of each note is a template, and the spectrogram of
the hardware clip is split into non-negative template activations (multiplicative updates). The
result names the *key*, in the voice the emulator will replay it with.

* ``template_events`` / ``build_templates``: the rendered note list and its template matrix;
* ``activations``: ``V ~ W @ H`` with ``H >= 0``;
* ``notes_from_activations``: thresholded, median-filtered activations as ``--events`` notes.

``Config`` carries every tunable (``ORGAN``: the values of the organ note; ``SYNTH``: the synth
preset, tuned on one clip). It is stored with the templates so ``transcribe`` reads the same
settings the templates were built with.

Results and limits: ``docs/research/organ-template-transcription.md``,
``docs/research/synth-template-transcription.md``.
"""

from __future__ import annotations

import argparse
import dataclasses
import json
import subprocess
import sys
from pathlib import Path
from typing import Any, Sequence

import emu_vs_hw
import note_offsets
import numpy as np

# ASSUMED: 61 keys from C2, the organ range; notes outside it are not found.
LO, HI = 36, 96
# EMPIRICAL: 48 kHz audio, 11.7 Hz bins, 85 ms window; chosen on the B3 clips, not swept.
NFFT, HOP, FMAX = 4096, 512, 6000.0
# EMPIRICAL: B3 Shade in-domain render (emulator organ audio, known notes), onset F1 0.70 at 50 ms;
# tuned on that one clip only (see docs/research/organ-template-transcription.md).
REL_THRESHOLD = 0.3
MIN_NOTE_S = 0.12  # EMPIRICAL: same run; shorter fragments are harmonic ghosts
MERGE_GAP_S = 0.15  # ASSUMED: joins activation dropouts inside one held key
MEDIAN_FRAMES = 5  # ASSUMED: 53 ms median filter on the activation, removes one-frame flicker
# EMPIRICAL: a detection starts 0.574 of a window before its note (median onset error of the B3
# Shade in-domain run, 0.049 s with the 85 ms window; same fraction at 22 kHz in the tests).
ONSET_BIAS_WINDOWS = 0.574
ITERATIONS = 300  # ASSUMED: multiplicative updates; the fit stops changing well before this
VELOCITY = 88


@dataclasses.dataclass(frozen=True)
class Config:
    """Every tunable of one transcription; the defaults are the organ values."""

    lo: int = LO
    hi: int = HI
    fmax: float = FMAX
    compress: float = 1.0  # magnitude power before the fit (1.0 = linear magnitude)
    settle_s: float = 0.25  # template window starts this long after the note on
    body_s: float | None = None  # template window length (None: until the release guard)
    whiten: int = 0  # divide each frame by its spectrum smoothed over this many bins (0 = off)
    nuisance: int = 0  # extra broadband columns (flat, 1/f) that absorb noise and never are notes
    rel: float = REL_THRESHOLD
    min_note_s: float = MIN_NOTE_S
    merge_gap_s: float = MERGE_GAP_S
    median: int = MEDIAN_FRAMES
    bias_windows: float = ONSET_BIAS_WINDOWS


ORGAN = Config()
# EMPIRICAL: tuned on the emulator render of the sci_fi_80s confirmed notes (known keys, 311 notes,
# `docs/research/synth-template-transcription.md` s2.2): onset F1 0.78 at 100 ms with pitch, median
# onset error -4 ms. Compression 0.7 (1.0 gives 0.73), 0.05 s settle and 0.5 s body
# (short stabs decay), two nuisance columns, onset bias 0.45 windows (0.57 gives +6 ms). Range 24 to
# 108 covers the confirmed notes (28 to 100). Never tuned on hardware audio or on a headline clip.
SYNTH = Config(
    lo=24, hi=108, compress=0.7, settle_s=0.05, body_s=0.5, nuisance=2, bias_windows=0.45
)
PRESETS = {"organ": ORGAN, "synth": SYNTH}


def spectrogram(x: np.ndarray, sr: int, fmax: float = FMAX) -> tuple[np.ndarray, np.ndarray]:
    """Magnitude STFT below ``fmax``: ``(bins x frames, frequencies)``."""
    n = 1 + (len(x) - NFFT) // HOP
    if n < 1:
        raise ValueError("audio shorter than one analysis window")
    idx = np.arange(NFFT)[None, :] + HOP * np.arange(n)[:, None]
    mag = np.abs(np.fft.rfft(x[idx] * np.hanning(NFFT), axis=1)).T
    freqs = np.fft.rfftfreq(NFFT, 1.0 / sr)
    keep = freqs <= fmax
    return mag[keep], freqs[keep]


def template_events(
    lo: int = LO, hi: int = HI, note_s: float = 1.0, gap_s: float = 0.5
) -> list[dict[str, Any]]:
    """One note per key, ``note_s`` long, ``note_s + gap_s`` apart (the template render)."""
    return [
        {
            "midi": m,
            "onset_s": gap_s + (note_s + gap_s) * i,
            "offset_s": gap_s + (note_s + gap_s) * i + note_s,
            "velocity": VELOCITY,
        }
        for i, m in enumerate(range(lo, hi + 1))
    ]


def resample(x: np.ndarray, sr: int, target: int) -> np.ndarray:
    """``x`` at ``target`` Hz by FFT truncation or zero padding (same bin grid as the templates)."""
    if sr == target:
        return x
    n = int(round(len(x) * target / sr))
    spec = np.fft.rfft(x)
    out = np.zeros(n // 2 + 1, dtype=complex)
    m = min(len(spec), len(out))
    out[:m] = spec[:m]
    return np.fft.irfft(out, n) * (n / len(x))


def prepare(mag: np.ndarray, cfg: Config) -> np.ndarray:
    """Magnitude to the fitted representation: power compression, optional spectral whitening.

    Whitening divides every frame by its moving average over ``cfg.whiten`` bins, so a different
    filter cutoff or tilt between the hardware and the emulator voice changes the fit less than
    the harmonic comb does.
    """
    out = mag**cfg.compress
    if cfg.whiten > 1:
        k = np.ones(cfg.whiten) / cfg.whiten
        env = np.apply_along_axis(lambda c: np.convolve(c, k, mode="same"), 0, out)
        out = out / (env + 1e-3 * out.max() + 1e-12)
    return out


def nuisance_columns(freqs: np.ndarray, n: int) -> np.ndarray:
    """Unit-norm broadband columns: flat, then 1/f (noise layers, hats, kick tails)."""
    cols = [np.ones_like(freqs), 1.0 / np.maximum(freqs, 50.0)][:n]
    return np.array([c / np.linalg.norm(c) for c in cols]).T.reshape(len(freqs), len(cols))


def build_templates(
    x: np.ndarray,
    sr: int,
    events: Sequence[dict[str, Any]],
    settle_s: float = 0.25,
    release_guard_s: float = 0.05,
    cfg: Config = ORGAN,
) -> np.ndarray:
    """Unit-norm mean spectrum of each rendered note (columns, in ``events`` order).

    ``cfg.nuisance`` broadband columns are appended after the notes.
    """
    mag, freqs = spectrogram(x, sr, cfg.fmax)
    mag = prepare(mag, cfg)
    t = np.arange(mag.shape[1]) * HOP / sr + NFFT / 2 / sr
    cols = []
    for e in events:
        start = e["onset_s"] + settle_s
        stop = e["offset_s"] - release_guard_s
        if cfg.body_s is not None:
            stop = min(stop, start + cfg.body_s)
        sel = (t >= start) & (t <= stop)
        v = mag[:, sel].mean(axis=1) if sel.any() else np.zeros(mag.shape[0])
        cols.append(v / (np.linalg.norm(v) + 1e-12))
    w = np.array(cols).T
    if cfg.nuisance:
        w = np.hstack([w, nuisance_columns(freqs, cfg.nuisance)])
    return w


def activations(v: np.ndarray, w: np.ndarray, iters: int = ITERATIONS) -> np.ndarray:
    """Non-negative ``H`` with ``v ~ w @ h`` (Lee-Seung multiplicative update, ``w`` fixed)."""
    h = np.full((w.shape[1], v.shape[1]), 0.1)
    wtv, wtw = w.T @ v, w.T @ w
    for _ in range(iters):
        h *= wtv / (wtw @ h + 1e-12)
    return h


def notes_from_activations(
    h: np.ndarray,
    sr: int,
    lo: int = LO,
    rel: float = REL_THRESHOLD,
    min_len: float = MIN_NOTE_S,
    merge_gap: float = MERGE_GAP_S,
    median: int = MEDIAN_FRAMES,
    bias_s: float | None = None,
) -> list[dict[str, Any]]:
    """Notes where the (median-filtered) activation of a key exceeds ``rel`` of the clip's peak."""
    norm = h / (np.percentile(h, 99.5) + 1e-12)
    pad = median // 2
    padded = np.pad(norm, ((0, 0), (pad, pad)), mode="edge")
    win = np.lib.stride_tricks.sliding_window_view(padded, median, axis=1)
    on = np.median(win, axis=-1) > rel
    dt = HOP / sr
    bias = ONSET_BIAS_WINDOWS * NFFT / sr if bias_s is None else bias_s
    out: list[dict[str, Any]] = []
    for i, row in enumerate(on):
        edges = np.diff(np.concatenate(([0], row.astype(int), [0])))
        for a, b in zip(np.flatnonzero(edges == 1), np.flatnonzero(edges == -1)):
            out.append(
                {
                    "midi": lo + i,
                    "onset_s": round(a * dt + bias, 4),
                    "offset_s": round(b * dt + bias, 4),
                    "velocity": VELOCITY,
                }
            )
    out.sort(key=lambda e: (e["onset_s"], e["midi"]))
    merged = note_offsets.merge_retriggers(out, merge_gap)
    return [e for e in merged if e["offset_s"] - e["onset_s"] >= min_len]


def transcribe(
    x: np.ndarray, sr: int, w: np.ndarray, lo: int = LO, cfg: Config = ORGAN
) -> dict[str, Any]:
    """The ``--events`` document of one clip (``w`` may end in ``cfg.nuisance`` extra columns)."""
    mag, _ = spectrogram(x, sr, cfg.fmax)
    h = activations(prepare(mag, cfg), w)[: w.shape[1] - cfg.nuisance]
    return {
        "source": "template-nnls",
        "events": notes_from_activations(
            h,
            sr,
            lo,
            cfg.rel,
            cfg.min_note_s,
            cfg.merge_gap_s,
            cfg.median,
            cfg.bias_windows * NFFT / sr,
        ),
        "pedal": [],
    }


def save_templates(
    path: Path, w: np.ndarray, lo: int = LO, cfg: Config = ORGAN, sr: int = 48000
) -> None:
    np.savez(path, w=w, lo=lo, sr=sr, config=json.dumps(dataclasses.asdict(cfg)))


def load_templates(path: Path) -> tuple[np.ndarray, int]:
    with np.load(path) as z:
        return z["w"], int(z["lo"])


def load_rate(path: Path) -> int:
    """Sample rate of the template render (48 kHz for a file from before it was stored)."""
    with np.load(path) as z:
        return int(z["sr"]) if "sr" in z else 48000


def load_config(path: Path) -> Config:
    """The ``Config`` saved with the templates (``ORGAN`` for a file from before ``Config``)."""
    with np.load(path) as z:
        return Config(**json.loads(str(z["config"]))) if "config" in z else ORGAN


def main(argv: Sequence[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    t = sub.add_parser("templates", help="Render one note per key with a program, save templates.")
    t.add_argument("--entry", required=True, help="Program path inside the backup.")
    t.add_argument("--backup", required=True)
    t.add_argument("--ns4", required=True)
    t.add_argument("--workdir", required=True)
    t.add_argument("--out", required=True, help="Templates .npz")
    t.add_argument("--preset", choices=sorted(PRESETS), default="organ")
    t.add_argument("--keep-arp", action="store_true", help="Synth: render with the arp / pattern.")
    t.add_argument("--flags", nargs=argparse.REMAINDER, default=[], help="Extra render flags.")
    r = sub.add_parser("transcribe", help="Notes of a hardware clip from saved templates.")
    r.add_argument("--wav", required=True)
    r.add_argument("--templates", required=True)
    r.add_argument("--at-s", type=float, default=0.0, help="Added to every time (video time).")
    r.add_argument("--out", required=True)
    a = ap.parse_args(argv)
    if a.cmd == "templates":
        cfg = PRESETS[a.preset]
        work = Path(a.workdir)
        work.mkdir(parents=True, exist_ok=True)
        ev = template_events(cfg.lo, cfg.hi)
        doc = work / "template_events.json"
        doc.write_text(json.dumps({"source": "templates", "events": ev, "pedal": []}))
        wav = work / "templates.wav"
        flags, entry_flags = list(a.flags), []
        if a.preset == "synth" and not a.keep_arp:
            import template_synth

            prog, edited = template_synth.program_without_arp(a.ns4, a.entry, a.backup, work)
            entry_flags = ["--program-file", str(prog)]
            print(json.dumps({"arp_off": edited}))
        cmd = emu_vs_hw.render_cmd(
            a.ns4, a.entry, a.backup, doc, wav, VELOCITY, flags + entry_flags
        )
        subprocess.run(cmd, check=True, capture_output=True)
        sr, x = emu_vs_hw.read_mono(wav)
        save_templates(
            Path(a.out), build_templates(x, sr, ev, cfg.settle_s, cfg=cfg), cfg.lo, cfg, sr
        )
        return 0
    w, lo = load_templates(Path(a.templates))
    cfg = load_config(Path(a.templates))
    sr, x = emu_vs_hw.read_mono(Path(a.wav))
    rate = load_rate(Path(a.templates))
    doc = transcribe(resample(x, sr, rate), rate, w, lo, cfg)
    for e in doc["events"]:
        e["onset_s"] = round(e["onset_s"] + a.at_s, 4)
        e["offset_s"] = round(e["offset_s"] + a.at_s, 4)
    Path(a.out).write_text(json.dumps(doc), encoding="utf-8")
    print(json.dumps({"notes": len(doc["events"])}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
