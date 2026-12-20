#!/usr/bin/env python3
"""Note transcription with the emulator's own voice as the dictionary (organ clips).

A piano transcriber hears the sounding pitch of an organ (a 16' drawbar is an octave below the key)
and re-triggers held keys under a Leslie. Here the emulator renders one note per key with the
clip's own program; the mean magnitude spectrum of each note is a template, and the spectrogram of
the hardware clip is split into non-negative template activations (multiplicative updates). The
result names the *key*, in the voice the emulator will replay it with.

* ``template_events`` / ``build_templates``: the rendered note list and its template matrix;
* ``activations``: ``V ~ W @ H`` with ``H >= 0``;
* ``notes_from_activations``: thresholded, median-filtered activations as ``--events`` notes.

Results and limits: ``docs/research/organ-template-transcription.md``.
"""

from __future__ import annotations

import argparse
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


def spectrogram(x: np.ndarray, sr: int) -> tuple[np.ndarray, np.ndarray]:
    """Magnitude STFT below ``FMAX``: ``(bins x frames, frequencies)``."""
    n = 1 + (len(x) - NFFT) // HOP
    if n < 1:
        raise ValueError("audio shorter than one analysis window")
    idx = np.arange(NFFT)[None, :] + HOP * np.arange(n)[:, None]
    mag = np.abs(np.fft.rfft(x[idx] * np.hanning(NFFT), axis=1)).T
    freqs = np.fft.rfftfreq(NFFT, 1.0 / sr)
    keep = freqs <= FMAX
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


def build_templates(
    x: np.ndarray,
    sr: int,
    events: Sequence[dict[str, Any]],
    settle_s: float = 0.25,
    release_guard_s: float = 0.05,
) -> np.ndarray:
    """Unit-norm mean spectrum of each rendered note (columns, in ``events`` order)."""
    mag, _ = spectrogram(x, sr)
    t = np.arange(mag.shape[1]) * HOP / sr + NFFT / 2 / sr
    cols = []
    for e in events:
        sel = (t >= e["onset_s"] + settle_s) & (t <= e["offset_s"] - release_guard_s)
        v = mag[:, sel].mean(axis=1) if sel.any() else np.zeros(mag.shape[0])
        cols.append(v / (np.linalg.norm(v) + 1e-12))
    return np.array(cols).T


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


def transcribe(x: np.ndarray, sr: int, w: np.ndarray, lo: int = LO) -> dict[str, Any]:
    """The ``--events`` document of one clip."""
    mag, _ = spectrogram(x, sr)
    return {
        "source": "template-nnls",
        "events": notes_from_activations(activations(mag, w), sr, lo),
        "pedal": [],
    }


def save_templates(path: Path, w: np.ndarray, lo: int = LO) -> None:
    np.savez(path, w=w, lo=lo)


def load_templates(path: Path) -> tuple[np.ndarray, int]:
    with np.load(path) as z:
        return z["w"], int(z["lo"])


def main(argv: Sequence[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    t = sub.add_parser("templates", help="Render one note per key with a program, save templates.")
    t.add_argument("--entry", required=True, help="Program path inside the backup.")
    t.add_argument("--backup", required=True)
    t.add_argument("--ns4", required=True)
    t.add_argument("--workdir", required=True)
    t.add_argument("--out", required=True, help="Templates .npz")
    r = sub.add_parser("transcribe", help="Notes of a hardware clip from saved templates.")
    r.add_argument("--wav", required=True)
    r.add_argument("--templates", required=True)
    r.add_argument("--at-s", type=float, default=0.0, help="Added to every time (video time).")
    r.add_argument("--out", required=True)
    a = ap.parse_args(argv)
    if a.cmd == "templates":
        work = Path(a.workdir)
        work.mkdir(parents=True, exist_ok=True)
        ev = template_events()
        doc = work / "template_events.json"
        doc.write_text(json.dumps({"source": "templates", "events": ev, "pedal": []}))
        wav = work / "templates.wav"
        cmd = emu_vs_hw.render_cmd(a.ns4, a.entry, a.backup, doc, wav, VELOCITY, [])
        subprocess.run(cmd, check=True, capture_output=True)
        sr, x = emu_vs_hw.read_mono(wav)
        save_templates(Path(a.out), build_templates(x, sr, ev))
        return 0
    w, lo = load_templates(Path(a.templates))
    sr, x = emu_vs_hw.read_mono(Path(a.wav))
    doc = transcribe(x, sr, w, lo)
    for e in doc["events"]:
        e["onset_s"] = round(e["onset_s"] + a.at_s, 4)
        e["offset_s"] = round(e["offset_s"] + a.at_s, 4)
    Path(a.out).write_text(json.dumps(doc), encoding="utf-8")
    print(json.dumps({"notes": len(doc["events"])}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
