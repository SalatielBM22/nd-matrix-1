import struct

import numpy as np
import pytest
import wav_stats as w

RATE = 8000


def riff(code: int, ch: int, bits: int, pcm: bytes) -> bytes:
    fmt = struct.pack("<HHIIHH", code, ch, RATE, RATE * ch * bits // 8, ch * bits // 8, bits)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def wav16(x: np.ndarray) -> bytes:
    return riff(1, x.shape[1], 16, (np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())


def wavf(x: np.ndarray) -> bytes:
    return riff(3, x.shape[1], 32, x.astype("<f4").tobytes())


def tone(hz: float, amp: float = 0.5, secs: float = 2.0) -> np.ndarray:
    t = np.arange(int(RATE * secs)) / RATE
    s = amp * np.sin(2 * np.pi * hz * t)
    return np.stack([s, s], axis=1)


def test_reads_pcm16_and_float32():
    x = tone(440)
    for blob in (wav16(x), wavf(x)):
        y, rate = w.read_wav(blob)
        assert rate == RATE and y.shape == x.shape
        assert np.max(np.abs(y - x)) < 1e-3


def test_rejects_garbage_and_unknown_formats():
    with pytest.raises(ValueError):
        w.read_wav(b"nope")
    with pytest.raises(ValueError):
        w.read_wav(riff(1, 2, 8, bytes(8)))


def test_silence_reports_zero_frames_and_no_centroid():
    s = w.stats(np.zeros((RATE * 2, 2)), RATE)
    assert s["zero_frame_share"] == 1.0
    assert s["centroid_hz_min_max"] is None and s["lr_correlation"] is None
    assert s["peak_dbfs"] == [pytest.approx(-180.0)] * 2


def test_tone_level_and_centroid():
    s = w.stats(tone(1000, 0.5), RATE)
    assert s["peak_dbfs"][0] == pytest.approx(-6.02, abs=0.05)
    assert s["rms_dbfs"][0] == pytest.approx(-9.03, abs=0.1)
    lo, hi = s["centroid_hz_min_max"]
    assert 900 < lo <= hi < 1100
    assert s["lr_correlation"] == pytest.approx(1.0)


def test_shape_error_ignores_gain_and_sees_tilt():
    a = tone(500) + tone(2000, 0.2)
    assert w.shape_error_db(a, a * 0.25, RATE) == pytest.approx(0.0, abs=1e-6)
    b = tone(500) + tone(2000, 0.02)
    assert w.shape_error_db(a, b, RATE) > 1.0
    assert w.shape_error_db(a, np.zeros_like(a), RATE) is None


def test_main_prints_json_for_one_and_two_files(tmp_path, capsys):
    p, q = tmp_path / "a.wav", tmp_path / "b.wav"
    p.write_bytes(wavf(tone(300)))
    q.write_bytes(wavf(np.zeros((RATE, 2))))
    assert w.main([str(p), str(q)]) == 0
    assert '"shape_error_db": null' in capsys.readouterr().out
    assert w.main([]) == 2


def test_extensible_header_is_read_by_its_sub_format():
    pcm = tone(440).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 0xFFFE, 2, RATE, RATE * 8, 8, 32)
    fmt += struct.pack("<HHI", 22, 32, 3) + struct.pack("<H", 3) + bytes(14)
    body = (
        b"WAVEfmt "
        + struct.pack("<I", len(fmt))
        + fmt
        + b"data"
        + struct.pack("<I", len(pcm))
        + pcm
    )
    y, rate = w.read_wav(b"RIFF" + struct.pack("<I", len(body)) + body)
    assert rate == RATE and y.shape[1] == 2 and np.max(np.abs(y)) > 0.4


def test_low_rate_leaves_out_bands_above_nyquist_without_nan():
    s = w.stats(tone(300), RATE)
    assert "8000-16000" not in s["band_mean_db"]
    assert all(np.isfinite(v) for v in s["band_mean_db"].values())
