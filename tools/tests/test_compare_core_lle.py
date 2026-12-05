import json
import struct

import compare_core_lle as c
import numpy as np
import pytest

R = c.COMMON_RATE


def wavf(x: np.ndarray, rate: int) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def note(rate: float, secs: float, on: float, f0: float = 200.0, amp: float = 0.3) -> np.ndarray:
    """Tone with a 2nd harmonic at -6 dB, silent before `on`, with a 5 ms attack."""
    t = np.arange(int(rate * secs)) / rate
    u = t - on  # the phase starts at the key, as a retriggered oscillator does
    x = amp * (np.sin(2 * np.pi * f0 * u) + 0.5 * np.sin(2 * np.pi * 2 * f0 * u))
    return x * np.clip(u / 0.005, 0.0, 1.0)


def test_resample_keeps_frequency_amplitude_and_length():
    n = 21700
    t = np.arange(n) / c.LLE_RATE
    y = c.resample_fft(0.5 * np.sin(2 * np.pi * 1000 * t), c.LLE_RATE)
    assert len(y) == 24576  # 21700 padded to 22222 = 2 * 11111, times 12288 / 11111
    mid = y[2000:8000]
    spec = np.abs(np.fft.rfft(mid * np.hanning(len(mid))))
    assert np.fft.rfftfreq(len(mid), 1 / R)[spec.argmax()] == pytest.approx(1000, abs=10)
    assert np.abs(mid).max() == pytest.approx(0.5, abs=0.02)


def test_onset_finds_the_delayed_start_and_none_for_silence():
    x = note(R, 0.5, 0.100)
    assert c.onset_s(x, R) == pytest.approx(0.100, abs=0.006)
    assert c.onset_s(np.zeros(R // 2), R) is None


def test_cut_pads_before_the_file_with_zeros():
    x = np.arange(1.0, 6.0)
    assert list(c.cut(x, -2, 5)) == [0, 0, 1, 2, 3]
    assert list(c.cut(x, 1, 3)) == [2, 3, 4]


def test_best_lag_recovers_a_shift():
    rng = np.random.default_rng(1)
    a = rng.standard_normal(4000)
    b = np.roll(a, -7)
    lag, peak = c.best_lag(a, b, 20)
    assert lag == 7 and peak > 0.99
    assert c.best_lag(a, b, 0)[0] == 0


def test_harmonics_read_the_overtone_ratio():
    x = note(R, 0.5, 0.0)[2400:]
    h = c.harmonic_db(x, R, 200.0, 3)
    assert h[1] - h[0] == pytest.approx(-6.0, abs=0.7)


def test_the_same_note_at_another_rate_gain_and_delay_matches():
    core = note(R, 0.5, 0.0)
    lle = 0.1 * note(c.LLE_RATE, 0.6, 0.0625)  # -20 dB, key-to-sound 0
    rep = c.compare(
        core, lle, c.LLE_RATE, core_on=0.0, lle_on=0.0625, core_off=0.3, lle_off=0.3625, f0=200.0
    )
    assert rep["held"]["diff_rms_db"] == pytest.approx(-20.0, abs=0.7)
    assert rep["held"]["seconds"] > 0.25
    assert rep["lle"]["latency_ms"] == pytest.approx(0.0, abs=6.0)
    assert rep["level_diff_db"]["peak_db"] == pytest.approx(20 * np.log10(0.1), abs=0.7)
    assert rep["null"]["gain_db"] == pytest.approx(20.0, abs=0.7)  # g scales lle up to core
    assert rep["null"]["residual_db"] < -25
    assert all(abs(v["diff"] + 20) < 1.0 for k, v in rep["bands_db"].items() if k in ("low", "mid"))
    assert rep["shape"]["mean_abs_db"] < 1.5
    assert rep["envelope"]["corr"] > 0.9


def test_a_different_spectrum_shows_in_bands_shape_and_harmonics():
    core = note(R, 0.5, 0.0)
    t = np.arange(len(core)) / R
    dark = 0.3 * np.sin(2 * np.pi * 200 * t) * np.clip(t / 0.005, 0, 1)  # no 2nd harmonic
    rep = c.compare(core, dark, R, f0=200.0)
    assert rep["null"]["residual_db"] > -12
    h = rep["harmonics_db"]
    assert h[1]["diff"] < -30


def test_a_silent_capture_is_reported_not_compared():
    rep = c.compare(note(R, 0.5, 0.0), np.zeros(R // 2), R)
    assert "error" in rep and rep["lle"]["onset_s"] is None
    assert "silent" in c.render(rep)


def test_main_reads_wavs_and_writes_json(tmp_path, capsys):
    a, b, j = tmp_path / "core.wav", tmp_path / "lle.wav", tmp_path / "r.json"
    a.write_bytes(wavf(note(R, 0.5, 0.0), R))
    b.write_bytes(wavf(0.2 * note(c.LLE_RATE, 0.5, 0.05), 43402))
    rc = c.main(
        [
            str(a),
            str(b),
            "--lle-on",
            "0.05",
            "--core-off",
            "0.3",
            "--lle-off",
            "0.35",
            "--f0",
            "200",
            "--json",
            str(j),
        ]
    )
    assert rc == 0
    out = capsys.readouterr().out
    assert "null:" in out and "harm  1" in out
    rep = json.loads(j.read_text())
    assert rep["release"]["core"]["blocks_db"] and "release_db_after_off" in rep["release"]["lle"]
