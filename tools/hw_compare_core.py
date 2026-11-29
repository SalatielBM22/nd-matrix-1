#!/usr/bin/env python3
"""Pure helpers of the hardware-vs-emulation comparison (`tools/hw_compare.py`).

No subprocess, no video, no firmware: spec checks, note events, LLE command arguments, resampling,
window cuts and the lossy-codec-robust scores read from an ``audio_compare`` JSON report. Procedure
and caveats: ``docs/research/hardware-comparison.md``.
"""

from __future__ import annotations

import json
import math
import struct
from pathlib import Path
from typing import Any, Sequence

import numpy as np

#: ARM timer tick of the LLE engine in Hz (`docs/specs/lle-engine.md`, "Who owns time"; D130).
LLE_TICK_HZ = 24_000
#: LLE host buffer rate in Hz: `nord_sharc::audio_clock::FRAME_RATE_HZ` = 1,388,875 / 32 (VERIFIED,
#: `docs/research/audio-clock.md`); exact in binary floating point.
LLE_FRAME_RATE_HZ = 43_402.34375
#: Band range of the shape score, Hz. EMPIRICAL: below 100 Hz the room and the video's high-pass
#: dominate, above 8 kHz the YouTube Opus audio is low-passed (hardware -69 to -74 dB re RMS there,
#: `docs/research/emulator-vs-hardware-audio.md`).
SHAPE_BAND_HZ = (100.0, 8000.0)
#: A band takes part in the shape score when both levels exceed this, dB. ASSUMED (tool convention
#: of `audio_compare`: its own floor is -90 dB, this one keeps codec noise out).
SHAPE_FLOOR_DB = -80.0
REQUIRED_KEYS = ("id", "entry", "at_s", "duration_s", "window_s", "notes")


def validate_spec(spec: dict[str, Any]) -> dict[str, Any]:
    """Checks the segment spec (raises ``ValueError`` naming the segment) and returns it."""
    segs = spec.get("segments")
    if not isinstance(segs, list) or not segs:
        raise ValueError("spec needs a non-empty 'segments' list")
    seen: set[str] = set()
    for seg in segs:
        for key in REQUIRED_KEYS:
            if key not in seg:
                raise ValueError(f"segment {seg.get('id', '?')} lacks '{key}'")
        if seg["id"] in seen:
            raise ValueError(f"duplicate segment id {seg['id']}")
        seen.add(seg["id"])
        lo, hi = seg["window_s"]
        if not 0 <= lo < hi <= seg["duration_s"]:
            raise ValueError(f"segment {seg['id']}: window_s must lie inside 0..duration_s")
        for n in seg["notes"]:
            if not (0 <= n["midi"] <= 127 and 0 <= n["onset_s"] < n["offset_s"]):
                raise ValueError(f"segment {seg['id']}: bad note {n}")
            if n["offset_s"] > seg["duration_s"]:
                raise ValueError(f"segment {seg['id']}: note ends after the clip: {n}")
    return spec


def note_events(seg: dict[str, Any]) -> dict[str, Any]:
    """The ``ns4 render-patch --events`` document of a segment (times from the clip start)."""
    events = []
    for n in seg["notes"]:
        e = {"midi": n["midi"], "onset_s": n["onset_s"], "offset_s": n["offset_s"]}
        if "velocity" in n:
            e["velocity"] = n["velocity"]
        events.append(e)
    doc: dict[str, Any] = {"events": events}
    if seg.get("pedal"):
        doc["pedal"] = [{"t": p["t"], "value": p["value"]} for p in seg["pedal"]]
    return doc


def lle_note_args(seg: dict[str, Any], velocity: int) -> list[str]:
    """``--note-on TICK:NOTE:VEL`` / ``--note-off TICK:NOTE`` arguments of ``lle_engine_run``.

    ASSUMED: tick 0 of the engine is clip time 0 (the host buffer starts with the first tick).
    Sustain pedal events are not forwarded: the binary has no pedal option.
    """
    args: list[str] = []
    for n in seg["notes"]:
        vel = int(n.get("velocity", velocity))
        args += [
            "--note-on",
            f"{round(n['onset_s'] * LLE_TICK_HZ)}:{n['midi']}:{vel}",
            "--note-off",
            f"{round(n['offset_s'] * LLE_TICK_HZ)}:{n['midi']}",
        ]
    return args


def lle_ticks(seg: dict[str, Any], tail_s: float = 0.0) -> int:
    """Ticks to run so the host buffer covers the clip (plus ``tail_s``)."""
    return math.ceil((seg["duration_s"] + tail_s) * LLE_TICK_HZ)


def resample_to(x: np.ndarray, rate_in: float, rate_out: int, half_taps: int = 16) -> np.ndarray:
    """Windowed-sinc resample along axis 0 (Kaiser beta 8, ``2 * half_taps`` taps per output).

    Output sample ``n`` sits at input time ``n * rate_in / rate_out``. When ``rate_out`` is lower
    the sinc cutoff drops to ``rate_out / rate_in`` of Nyquist (anti-alias, taps widen to match).
    numpy only (CI installs no scipy). ASSUMED: 32 taps and beta 8 are plenty for a scoring
    tool. The unit tests check the passband and the attenuation of a tone above the new Nyquist
    (both branches); they do not compare with a reference resampler.
    """
    if float(rate_in) == float(rate_out):
        return x
    step = rate_in / rate_out
    fc = min(1.0, rate_out / rate_in)
    width = int(np.ceil(half_taps / fc))
    n_out = int((len(x) - 1) / step) + 1
    taps = np.arange(-width + 1, width + 1)
    flat = x.reshape(len(x), -1)
    out = np.zeros((n_out, flat.shape[1]))
    for lo in range(0, n_out, 8192):
        u = np.arange(lo, min(lo + 8192, n_out)) * step
        i0 = np.floor(u).astype(np.int64)
        d = (i0[:, None] + taps[None, :]) - u[:, None]  # input position minus output position
        win = np.i0(8.0 * np.sqrt(np.clip(1.0 - (d / width) ** 2, 0.0, 1.0))) / np.i0(8.0)
        w = fc * np.sinc(fc * d) * win
        idx = np.clip(i0[:, None] + taps[None, :], 0, len(x) - 1)
        valid = (i0[:, None] + taps[None, :] >= 0) & (i0[:, None] + taps[None, :] < len(x))
        w = np.where(valid, w, 0.0)
        out[lo : lo + len(u)] = np.einsum("nk,nkc->nc", w, flat[idx])
    return out.reshape((n_out,) + x.shape[1:])


def cut_window(x: np.ndarray, rate: int, window_s: Sequence[float]) -> np.ndarray:
    """Frames of ``x`` inside ``window_s`` (seconds), zero padded when the signal is shorter."""
    a, b = (round(t * rate) for t in window_s)
    out = np.zeros((b - a,) + x.shape[1:], dtype=x.dtype)
    seg = x[a:b]
    out[: len(seg)] = seg
    return out


def write_wav_f32(path: Path, x: np.ndarray, rate: int) -> None:
    """Writes ``x`` (frames, channels) as 32-bit float WAV (format tag 3)."""
    x = np.asarray(x, dtype="<f4")
    if x.ndim == 1:
        x = x[:, None]
    data = x.tobytes()
    ch = x.shape[1]
    fmt = struct.pack("<HHIIHH", 3, ch, rate, rate * ch * 4, ch * 4, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(data)) + data
    path.write_bytes(b"RIFF" + struct.pack("<I", len(body)) + body)


def read_wav(path: Path) -> tuple[int, np.ndarray]:
    """Reads PCM 16/24/32 or float32 WAV into ``(rate, float frames x channels)``."""
    raw = path.read_bytes()
    if raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a RIFF/WAVE file")
    pos, fmt, data = 12, None, b""
    while pos + 8 <= len(raw):
        tag, size = raw[pos : pos + 4], struct.unpack_from("<I", raw, pos + 4)[0]
        body = raw[pos + 8 : pos + 8 + size]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body)
        elif tag == b"data":
            data = body
        pos += 8 + size + (size & 1)
    if fmt is None:
        raise ValueError(f"{path}: no fmt chunk")
    tag, ch, rate, _, _, bits = fmt
    if tag == 3 and bits == 32:
        x = np.frombuffer(data[: len(data) // 4 * 4], dtype="<f4").astype(np.float64)
    elif tag in (1, 0xFFFE) and bits == 16:
        x = np.frombuffer(data[: len(data) // 2 * 2], dtype="<i2") / 32768.0
    elif tag in (1, 0xFFFE) and bits == 32:
        x = np.frombuffer(data[: len(data) // 4 * 4], dtype="<i4") / 2147483648.0
    elif tag in (1, 0xFFFE) and bits == 24:
        b = (
            np.frombuffer(data[: len(data) // 3 * 3], dtype=np.uint8)
            .reshape(-1, 3)
            .astype(np.int32)
        )
        v = b[:, 0] | (b[:, 1] << 8) | (b[:, 2] << 16)
        x = np.where(v >= 1 << 23, v - (1 << 24), v) / 8388608.0
    else:
        raise ValueError(f"{path}: unsupported WAV format {tag}/{bits}")
    n = len(x) // ch
    return rate, x[: n * ch].reshape(n, ch)


def shape_scores(report: dict[str, Any]) -> dict[str, float | None]:
    """Level-free spectral scores of an ``audio_compare`` JSON report (third-octave bands).

    ``diff = test_db - ref_db`` per band inside ``SHAPE_BAND_HZ`` where both exceed
    ``SHAPE_FLOOR_DB``. ``shape_mean_abs_db`` is the mean ``|diff - mean(diff)|``: a pure level or
    gain offset (unknown for a video recording) cancels. ``tilt_db_oct`` is the least-squares slope
    of ``diff`` against ``log2(f)``: positive means the test is brighter. ``None`` when fewer than
    five bands take part.
    """
    lo, hi = SHAPE_BAND_HZ
    bands = [
        b
        for b in report["spectrum"]["bands"]
        if lo <= b["centre_hz"] <= hi and min(b["ref_db"], b["test_db"]) > SHAPE_FLOOR_DB
    ]
    if len(bands) < 5:
        return {"shape_mean_abs_db": None, "tilt_db_oct": None, "bands": len(bands)}
    diff = np.array([b["diff_db"] for b in bands])
    octs = np.log2([b["centre_hz"] for b in bands])
    tilt = float(np.polyfit(octs, diff, 1)[0])
    return {
        "shape_mean_abs_db": round(float(np.mean(np.abs(diff - diff.mean()))), 3),
        "tilt_db_oct": round(tilt, 3),
        "bands": len(bands),
    }


def score_row(report: dict[str, Any]) -> dict[str, Any]:
    """One result row: status, level (unreliable for video), shape scores, decay difference."""
    status = report["status"]
    row: dict[str, Any] = {"status": status, "silent_test": status.endswith("test_silent")}
    if status != "compared":
        return row
    seg = report["segments"][0]
    ref, test = seg["reference_envelope"], seg["test_envelope"]
    decay = None
    if ref["decay_db_s"] is not None and test["decay_db_s"] is not None:
        decay = round(test["decay_db_s"] - ref["decay_db_s"], 3)
    row.update(
        rms_diff_db=report["level"]["rms_diff_db"],
        decay_diff_db_s=decay,
        corr=report["alignment"]["correlation"],
        **shape_scores(report),
    )
    return row


def load_report(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))
