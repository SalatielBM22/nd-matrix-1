"""Tests for tools/hw_compare.py and tools/hw_compare_core.py (synthetic signals only)."""

from __future__ import annotations

import copy
import json
import sys
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import hw_compare as hc  # noqa: E402
import hw_compare_core as core  # noqa: E402

SPEC_PATH = Path(__file__).resolve().parents[2] / "docs/research/data/hw_compare_segments.json"
SEG = {
    "id": "s",
    "entry": "Program/Bank A/X.ns4p",
    "at_s": 10.0,
    "duration_s": 3.0,
    "window_s": [0.5, 2.5],
    "notes": [
        {"midi": 60, "onset_s": 0.0, "offset_s": 1.0, "velocity": 50},
        {"midi": 64, "onset_s": 0.5, "offset_s": 2.0},
    ],
}


def bands(diffs, centres=None):
    centres = centres or [125.0 * 2 ** (i / 3) for i in range(len(diffs))]
    return {
        "spectrum": {
            "bands": [
                {"centre_hz": c, "ref_db": -30.0, "test_db": -30.0 + d, "diff_db": d}
                for c, d in zip(centres, diffs)
            ]
        }
    }


def test_committed_spec_is_valid():
    spec = core.validate_spec(json.loads(SPEC_PATH.read_text(encoding="utf-8")))
    assert len(spec["segments"]) >= 3


@pytest.mark.parametrize(
    "mutate, text",
    [
        (lambda s: s.pop("window_s"), "lacks 'window_s'"),
        (lambda s: s.update(window_s=[0.5, 9.0]), "window_s must lie inside"),
        (lambda s: s.update(window_s=[1.0, 1.0]), "window_s must lie inside"),
        (lambda s: s["notes"][0].update(midi=200), "bad note"),
        (lambda s: s["notes"][0].update(offset_s=0.0), "bad note"),
        (lambda s: s["notes"][0].update(offset_s=3.5), "ends after the clip"),
    ],
)
def test_validate_spec_rejects(mutate, text):
    seg = copy.deepcopy(SEG)
    mutate(seg)
    with pytest.raises(ValueError, match=text):
        core.validate_spec({"segments": [seg]})


def test_validate_spec_rejects_empty_and_duplicates():
    with pytest.raises(ValueError, match="non-empty"):
        core.validate_spec({"segments": []})
    with pytest.raises(ValueError, match="duplicate"):
        core.validate_spec({"segments": [SEG, SEG]})


def test_note_events_keep_velocity_and_pedal():
    seg = {**SEG, "pedal": [{"t": 0.2, "value": 127, "extra": 1}]}
    doc = core.note_events(seg)
    assert doc["events"][0] == {"midi": 60, "onset_s": 0.0, "offset_s": 1.0, "velocity": 50}
    assert "velocity" not in doc["events"][1]
    assert doc["pedal"] == [{"t": 0.2, "value": 127}]
    assert "pedal" not in core.note_events(SEG)


def test_lle_note_args_are_ticks_at_24_khz():
    args = core.lle_note_args(SEG, 100)
    assert args == [
        "--note-on", "0:60:50", "--note-off", "24000:60",
        "--note-on", "12000:64:100", "--note-off", "48000:64",
    ]  # fmt: skip
    assert core.lle_ticks(SEG) == 72_000
    assert core.lle_ticks(SEG, 0.5) == 84_000


def test_lle_frame_rate_is_the_exact_fraction():
    assert core.LLE_FRAME_RATE_HZ == 1_388_875 / 32


def test_resample_keeps_the_tone_and_scales_the_length():
    rate = core.LLE_FRAME_RATE_HZ
    t = np.arange(int(rate * 2)) / rate
    x = np.sin(2 * np.pi * 1000.0 * t)
    y = core.resample_to(x, rate, 48000)
    assert abs(len(y) - 96000) <= 2
    spec = np.abs(np.fft.rfft(y[: 1 << 16] * np.hanning(1 << 16)))
    peak_hz = np.argmax(spec) * 48000 / (1 << 16)
    assert abs(peak_hz - 1000.0) < 1.0
    assert 0.95 < np.max(np.abs(y[2000:-2000])) < 1.05
    assert core.resample_to(x, 48000.0, 48000) is x


def test_resample_handles_two_channels():
    x = np.zeros((4340, 2))
    x[:, 1] = 0.5
    y = core.resample_to(x, core.LLE_FRAME_RATE_HZ, 48000)
    assert y.shape[1] == 2 and abs(y[2000:-2000, 1].mean() - 0.5) < 0.01


def test_cut_window_pads_a_short_signal():
    x = np.arange(100.0)[:, None]
    y = core.cut_window(x, 10, [2.0, 5.0])
    assert y.shape == (30, 1) and y[0, 0] == 20.0 and y[-1, 0] == 49.0
    z = core.cut_window(x, 10, [9.0, 11.0])
    assert z.shape == (20, 1) and z[9, 0] == 99.0 and z[10, 0] == 0.0


def test_wav_round_trip_float_and_pcm(tmp_path):
    x = np.stack([np.linspace(-0.5, 0.5, 64), np.linspace(0.5, -0.5, 64)], axis=1)
    p = tmp_path / "a.wav"
    core.write_wav_f32(p, x, 48000)
    rate, y = core.read_wav(p)
    assert rate == 48000 and y.shape == (64, 2) and np.allclose(x, y, atol=1e-7)
    core.write_wav_f32(tmp_path / "m.wav", x[:, 0], 44100)
    assert core.read_wav(tmp_path / "m.wav")[1].shape == (64, 1)

    import wave

    for width, scale in ((2, 32767), (4, 2**31 - 1)):
        q = tmp_path / f"p{width}.wav"
        with wave.open(str(q), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(width)
            w.setframerate(8000)
            dtype = "<i2" if width == 2 else "<i4"
            w.writeframes((x[:, 0] * scale).astype(dtype).tobytes())
        assert np.allclose(core.read_wav(q)[1][:, 0], x[:, 0], atol=1e-3)


def test_read_wav_rejects_garbage(tmp_path):
    p = tmp_path / "bad.wav"
    p.write_bytes(b"not a wav at all")
    with pytest.raises(ValueError, match="not a RIFF"):
        core.read_wav(p)


def test_shape_score_ignores_a_pure_level_offset():
    s = core.shape_scores(bands([-7.0] * 12))
    assert s["shape_mean_abs_db"] == 0.0 and abs(s["tilt_db_oct"]) < 1e-9 and s["bands"] == 12


def test_shape_score_tilt_and_scatter():
    centres = [200.0 * 2**i for i in range(6)]  # one octave apart
    s = core.shape_scores(bands([0, 1, 2, 3, 4, 5], centres))
    assert abs(s["tilt_db_oct"] - 1.0) < 1e-9
    assert abs(s["shape_mean_abs_db"] - 1.5) < 1e-9  # mean |d - 2.5| = (2.5+1.5+.5)*2/6


def test_shape_score_band_range_and_floor():
    centres = [50.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 9000.0]
    rep = bands([30.0] * 8, centres)
    rep["spectrum"]["bands"][3]["ref_db"] = -90.0  # below the floor: dropped
    s = core.shape_scores(rep)
    assert s["bands"] == 5  # 100, 200, 800, 1600, 3200
    thin = core.shape_scores(bands([1, 2, 3, 4]))
    assert thin == {"shape_mean_abs_db": None, "tilt_db_oct": None, "bands": 4}


def report(status="compared", decay=(-3.0, -5.0), rms=-2.0):
    rep = bands([1.0, 2.0, 0.0, 1.0, 2.0, 1.0], [150.0 * 2**i for i in range(6)])
    rep.update(
        status=status,
        level={"rms_diff_db": rms},
        alignment={"correlation": 0.5},
        segments=[
            {
                "reference_envelope": {"decay_db_s": decay[0]},
                "test_envelope": {"decay_db_s": decay[1]},
            }
        ],
    )
    return rep


def test_score_row_compared_and_decay_difference():
    row = core.score_row(report())
    assert row["status"] == "compared" and not row["silent_test"]
    assert row["decay_diff_db_s"] == -2.0 and row["rms_diff_db"] == -2.0 and row["corr"] == 0.5
    assert row["shape_mean_abs_db"] is not None
    assert core.score_row(report(decay=(None, -5.0)))["decay_diff_db_s"] is None


def test_score_row_flags_a_silent_test_render_without_numbers():
    row = core.score_row(report(status="gap_test_silent"))
    assert row == {"status": "gap_test_silent", "silent_test": True}
    assert core.score_row(report(status="gap_ref_silent"))["silent_test"] is False


def test_load_report_reads_json(tmp_path):
    p = tmp_path / "r.json"
    p.write_text('{"status": "exact"}', encoding="utf-8")
    assert core.load_report(p) == {"status": "exact"}


def test_exe_resolves_with_and_without_suffix(tmp_path):
    f = tmp_path / "tool.exe"
    f.write_bytes(b"")
    assert hc.exe(str(tmp_path / "tool")) == f.resolve()
    assert hc.exe(str(f)) == f.resolve()
    with pytest.raises(SystemExit, match="binary not found"):
        hc.exe(str(tmp_path / "missing"))


def test_markdown_rows_and_missing_engine():
    rows = [
        {
            "id": "a",
            "fast": {"status": "compared", "shape_mean_abs_db": 2.0, "tilt_db_oct": -0.5,
                     "rms_diff_db": -3.0, "decay_diff_db_s": None, "corr": 0.4},
            "lle": {"status": "gap_test_silent", "silent_test": True},
        },
        {"id": "b", "fast": {"status": "compared"}},
    ]  # fmt: skip
    text = hc.markdown(rows)
    assert "| a | fast | compared | 2.0 | -0.5 | -3.0 | 0.4 |" in text
    assert "| a | lle | gap_test_silent | - | - | - | - |" in text
    assert "| b | lle" not in text


def test_parser_defaults_and_flags():
    args = hc.build_parser().parse_args(
        ["--video", "v", "--backup", "b", "--workdir", "w", "--skip-lle", "--only", "x", "y"]
    )
    assert args.skip_lle and not args.skip_fast and args.only == ["x", "y"]
    assert args.lle_dir == "target/lle_img" and Path(args.spec) == hc.DEFAULT_SPEC


def fake_run_factory(calls, status="compared"):
    def fake(cmd, check=True):
        calls.append([str(c) for c in cmd])
        if "--json-out" in cmd:
            out = Path(cmd[cmd.index("--json-out") + 1])
            out.write_text(json.dumps(report(status=status)), encoding="utf-8")

        class R:
            stdout = ""

        return R()

    return fake


def test_score_cuts_both_files_to_the_window_and_calls_audio_compare(tmp_path, monkeypatch):
    calls: list[list[str]] = []
    monkeypatch.setattr(hc, "run", fake_run_factory(calls))
    monkeypatch.setattr(hc, "exe", lambda name: Path(name))
    x = np.tile(np.linspace(-0.1, 0.1, 4800 * 3)[:, None], (1, 2))
    hw, test = tmp_path / "hw.wav", tmp_path / "fast.wav"
    core.write_wav_f32(hw, x, 48000)
    core.write_wav_f32(test, x[:, 0], 48000)  # mono render is widened
    args = hc.build_parser().parse_args(
        ["--video", "v", "--backup", "b", "--workdir", str(tmp_path), "--audio-compare", "ac"]
    )
    row = hc.score(args, SEG, hw, test, "fast")
    assert row["status"] == "compared"
    for name in ("fast_hw_win.wav", "fast_test_win.wav"):
        rate, y = core.read_wav(tmp_path / name)
        assert rate == 48000 and y.shape == (96000, 2)  # 2.0 s window
    assert calls[0][0] == "ac" and "--json-out" in calls[0]


def test_run_segment_fast_only_with_fake_tools(tmp_path, monkeypatch):
    calls: list[list[str]] = []
    monkeypatch.setattr(hc, "run", fake_run_factory(calls))
    monkeypatch.setattr(hc, "exe", lambda name: Path(name))
    x = np.zeros((48000 * 3, 2))
    monkeypatch.setattr(
        hc, "extract_clip", lambda v, s, out: (core.write_wav_f32(out, x, 48000), out)[1]
    )
    monkeypatch.setattr(
        hc,
        "render_fast",
        lambda a, s, w: (core.write_wav_f32(w / "fast.wav", x, 48000), w / "fast.wav")[1],
    )
    args = hc.build_parser().parse_args(
        ["--video", "v", "--backup", "b", "--workdir", str(tmp_path), "--skip-lle"]
    )
    row = hc.run_segment(args, SEG)
    assert row["id"] == "s" and "fast" in row and "lle" not in row


def test_render_lle_resamples_and_caches(tmp_path, monkeypatch):
    calls: list[list[str]] = []
    rate = core.LLE_FRAME_RATE_HZ

    def fake(cmd, check=True):
        calls.append([str(c) for c in cmd])
        raw = Path(cmd[cmd.index("--wav") + 1])
        t = np.arange(int(rate)) / rate
        # the real binary writes the host rate rounded to an integer in the header
        core.write_wav_f32(raw, np.stack([np.sin(2 * np.pi * 440 * t)] * 2, axis=1), round(rate))

        class R:
            stdout = "digest 0"

        return R()

    monkeypatch.setattr(hc, "run", fake)
    monkeypatch.setattr(hc, "exe", lambda name: Path(name))
    args = hc.build_parser().parse_args(
        ["--video", "v", "--backup", "b", "--workdir", str(tmp_path), "--lle-run", "lle"]
    )
    out = hc.render_lle(args, SEG, tmp_path)
    r, y = core.read_wav(out)
    assert r == 48000 and abs(len(y) - 48000 * 43402 / 43402.34375) < 200
    assert "--note-on" in calls[0] and calls[0][calls[0].index("--ticks") + 1] == "72000"
    assert hc.render_lle(args, SEG, tmp_path) == out and len(calls) == 1  # cached


def test_reencode_runs_ffmpeg_twice_and_names_the_output(tmp_path, monkeypatch):
    calls: list[list[str]] = []
    monkeypatch.setattr(hc, "run", fake_run_factory(calls))
    monkeypatch.setattr(hc.shutil, "which", lambda name: "ffmpeg")
    out = hc.reencode(tmp_path / "hw.wav", "32k")
    assert out == tmp_path / "codec_32k.wav"
    assert len(calls) == 2 and "libopus" in calls[0] and "32k" in calls[0]
    monkeypatch.setattr(hc.shutil, "which", lambda name: None)
    with pytest.raises(SystemExit, match="ffmpeg not found"):
        hc.reencode(tmp_path / "hw.wav", "32k")


def test_run_segment_scores_the_codec_floor(tmp_path, monkeypatch):
    calls: list[list[str]] = []
    monkeypatch.setattr(hc, "run", fake_run_factory(calls))
    monkeypatch.setattr(hc, "exe", lambda name: Path(name))
    x = np.zeros((48000 * 3, 2))
    monkeypatch.setattr(
        hc, "extract_clip", lambda v, s, out: (core.write_wav_f32(out, x, 48000), out)[1]
    )
    monkeypatch.setattr(
        hc,
        "reencode",
        lambda hw, br: (
            core.write_wav_f32(hw.with_name(f"c{br}.wav"), x, 48000),
            hw.with_name(f"c{br}.wav"),
        )[1],
    )
    args = hc.build_parser().parse_args(
        ["--video", "v", "--backup", "b", "--workdir", str(tmp_path), "--skip-lle", "--skip-fast",
         "--codec-floor", "128k"]
    )  # fmt: skip
    row = hc.run_segment(args, SEG)
    assert row["codec_128k"]["status"] == "compared" and "fast" not in row


def tone_db(freq, rate_in, rate_out):
    t = np.arange(rate_in) / rate_in
    y = core.resample_to(np.sin(2 * np.pi * freq * t), rate_in, rate_out)
    assert abs(len(y) - rate_out) <= 1
    return 20 * np.log10(np.abs(y[200:-200]).max())


def test_resample_passband_is_flat_in_both_directions():
    for freq in (1000.0, 10000.0):
        assert abs(tone_db(freq, 96000, 32000)) < 0.05  # downsample branch (cutoff below 1)
    for freq in (1000.0, 10000.0, 18000.0):
        assert abs(tone_db(freq, 43402, 48000)) < 0.05  # upsample branch


def test_resample_downsample_removes_a_tone_above_the_new_nyquist():
    # 20 kHz and 30 kHz would alias to 12 kHz and 2 kHz at 32 kHz; measured -84 and -99 dB
    assert tone_db(20000.0, 96000, 32000) < -60.0
    assert tone_db(30000.0, 96000, 32000) < -60.0
