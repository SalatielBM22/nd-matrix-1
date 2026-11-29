"""Level, envelope, spectrum and stereo statistics of one or two WAV renders (A:52 comparison).

Reads 16-bit PCM or 32-bit float WAV (any rate, 1 or 2 channels), prints one JSON document:
peak and RMS per channel (dBFS), RMS per 0.5 s block, spectral centroid range over the 0.5 s
blocks that carry signal (the wah movement), mean band levels, L/R correlation and the share of
exactly-zero frames. With two files it also reports the level-free spectral shape error (dB,
100 Hz to 8 kHz, gain offset removed) over the common length.

Usage: python tools/wav_stats.py A.wav [B.wav]
Provenance: EMPIRICAL (measurement script; no constant here comes from the firmware).
"""

import json
import struct
import sys

import numpy as np

BLOCK_S = 0.5
FLOOR = 1e-9
BANDS_HZ = [(50, 200), (200, 800), (800, 3200), (3200, 8000), (8000, 16000)]
SHAPE_HZ = (100.0, 8000.0)


def read_wav(data: bytes) -> tuple[np.ndarray, int]:
    """`(frames x channels float64 in -1..1, sample rate)` of a PCM16 or float32 RIFF WAV."""
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError("not a RIFF WAVE file")
    pos, fmt, fmt_body, pcm = 12, None, b"", None
    while pos + 8 <= len(data):
        tag, size = data[pos : pos + 4], struct.unpack_from("<I", data, pos + 4)[0]
        body = data[pos + 8 : pos + 8 + size]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body, 0)
            fmt_body = body
        elif tag == b"data":
            pcm = body
        pos += 8 + size + (size & 1)
    if fmt is None or pcm is None:
        raise ValueError("missing fmt or data chunk")
    code, ch, rate, _, _, bits = fmt
    if code == 0xFFFE and len(fmt_body) >= 26:  # WAVE_FORMAT_EXTENSIBLE: sub-format code first
        code = struct.unpack_from("<H", fmt_body, 24)[0]
    if (code, bits) == (3, 32):
        x = np.frombuffer(pcm[: len(pcm) // 4 * 4], dtype="<f4").astype(np.float64)
    elif (code, bits) == (1, 16):
        x = np.frombuffer(pcm[: len(pcm) // 2 * 2], dtype="<i2").astype(np.float64) / 32768.0
    else:
        raise ValueError(f"unsupported format code {code} bits {bits}")
    return x[: len(x) // ch * ch].reshape(-1, ch), rate


def db(x: float) -> float:
    """`x` in dB with a floor of -180 dB."""
    return float(20.0 * np.log10(max(x, FLOOR)))


def centroid(block: np.ndarray, rate: int) -> float | None:
    """Spectral centroid in Hz of the mono mix of `block`, None when it is silent."""
    m = block.mean(axis=1)
    if np.sqrt(np.mean(m * m)) < 1e-6:
        return None
    mag = np.abs(np.fft.rfft(m * np.hanning(len(m))))
    f = np.fft.rfftfreq(len(m), 1.0 / rate)
    return float(np.sum(f * mag) / np.sum(mag))


def log_spectrum(x: np.ndarray, rate: int, n: int = 8192) -> tuple[np.ndarray, np.ndarray]:
    """Welch-style mean power spectrum (dB) of the mono mix and its frequency axis."""
    m = x.mean(axis=1)
    if len(m) < n:
        m = np.pad(m, (0, n - len(m)))
    win, acc, cnt = np.hanning(n), np.zeros(n // 2 + 1), 0
    for i in range(0, len(m) - n + 1, n // 2):
        acc += np.abs(np.fft.rfft(m[i : i + n] * win)) ** 2
        cnt += 1
    acc = acc / cnt
    # Relative floor (-140 dB below the peak bin) so the result does not depend on the gain.
    return 10.0 * np.log10(acc + acc.max() * 1e-14 + 1e-30), np.fft.rfftfreq(n, 1.0 / rate)


def shape_error_db(a: np.ndarray, b: np.ndarray, rate: int) -> float | None:
    """RMS dB difference of the mean spectra in 100 Hz to 8 kHz with the gain offset removed."""
    n = min(len(a), len(b))
    if np.max(np.abs(a[:n])) < 1e-6 or np.max(np.abs(b[:n])) < 1e-6:
        return None
    sa, f = log_spectrum(a[:n], rate)
    sb, _ = log_spectrum(b[:n], rate)
    k = (f >= SHAPE_HZ[0]) & (f <= SHAPE_HZ[1])
    d = sa[k] - sb[k]
    return float(np.sqrt(np.mean((d - d.mean()) ** 2)))


def stats(x: np.ndarray, rate: int) -> dict:
    """The statistics of one render."""
    blk = max(1, round(BLOCK_S * rate))
    rms_blocks = [db(np.sqrt(np.mean(x[i : i + blk] ** 2))) for i in range(0, len(x), blk)]
    cents = [c for i in range(0, len(x), blk) if (c := centroid(x[i : i + blk], rate)) is not None]
    spec, f = log_spectrum(x, rate)
    # a band with no bin (above Nyquist at low rates) is left out instead of giving NaN
    bands = {
        f"{lo}-{hi}": float(np.mean(spec[sel]))
        for lo, hi in BANDS_HZ
        if (sel := (f >= lo) & (f < hi)).any()
    }
    corr = None
    if x.shape[1] == 2 and np.std(x[:, 0]) > 1e-9 and np.std(x[:, 1]) > 1e-9:
        corr = float(np.corrcoef(x[:, 0], x[:, 1])[0, 1])
    return {
        "frames": int(len(x)),
        "rate": rate,
        "seconds": len(x) / rate,
        "zero_frame_share": float(np.mean(np.all(x == 0.0, axis=1))),
        "peak_dbfs": [db(np.max(np.abs(x[:, c]))) for c in range(x.shape[1])],
        "rms_dbfs": [db(np.sqrt(np.mean(x[:, c] ** 2))) for c in range(x.shape[1])],
        "rms_block_dbfs": rms_blocks,
        "centroid_hz_min_max": [min(cents), max(cents)] if cents else None,
        "band_mean_db": bands,
        "lr_correlation": corr,
    }


def main(argv: list[str]) -> int:
    """CLI: one or two WAV paths, JSON on stdout."""
    if not 1 <= len(argv) <= 2:
        print(__doc__)
        return 2
    wavs = []
    for p in argv:
        with open(p, "rb") as f:
            wavs.append(read_wav(f.read()))
    out = {p: stats(*w) for p, w in zip(argv, wavs, strict=True)}
    if len(wavs) == 2:
        (a, ra), (b, rb) = wavs
        out["shape_error_db"] = shape_error_db(a, b, ra) if ra == rb else "rates differ"
    print(json.dumps(out, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
