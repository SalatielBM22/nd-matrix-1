import csv
import struct

import lle_census_tap as tap
import lle_program_census as p
import lle_synth_tap_census as t
import numpy as np


def wavf(x: np.ndarray, rate: int = 48000) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def sine(amp: float, rate: int = 48000, secs: float = 0.6) -> np.ndarray:
    n = int(rate * secs)
    x = amp * np.sin(2 * np.pi * 220 * np.arange(n) / rate)
    x[:100] = 0.0
    return x


CAUSE = {
    "entry": "Program/Bank A/Tap Probe.ns4p",
    "name": "Tap Probe",
    "layers": "synth_a:Analog",
    "arp": "0",
    "probe_peak": "0.05",
}


def world(tmp_path, lane=None, host=None, native=None, log=True):
    sid = p.slug(CAUSE["entry"])
    wav = tmp_path / sid / "wav_tap"
    wav.mkdir(parents=True)
    if log:
        (tmp_path / sid / "log_tap.txt").write_text("pno2 driven\nwrote pins_tap.txt\n")
    for name, x in ((f"pno-key_12000_{p.TAP_CHIP}.wav", lane), ("pno-key_12000.wav", host)):
        if x is not None:
            (wav / name).write_bytes(wavf(x))
    if native is not None:
        (tmp_path / "native").mkdir()
        (tmp_path / "native" / "Tap_Probe_def.wav").write_bytes(wavf(native))
    return tmp_path


def test_a_tapped_program_is_compared_with_the_native_level_gap(tmp_path):
    w = world(tmp_path, lane=sine(0.01), host=sine(0.01), native=sine(0.1))
    r = t.program_row(w, CAUSE)
    assert r["status"] == "compared"
    assert abs(r["lane_minus_native_db"] + 20.0) < 0.5
    assert r["silent_why"] == ""


def test_a_silent_run_names_its_reason(tmp_path):
    w = world(tmp_path, lane=np.zeros(1000), host=np.zeros(1000), native=sine(0.1))
    r = t.program_row(w, CAUSE)
    assert r["status"] == "silent" and "boot recall" in r["silent_why"]
    assert "Master Clock" in t.silent_why({**r, "arp": "1"})
    assert "unknown first" not in t.silent_why({**r, "name": "Ghost Melody"})
    assert "first missing step unknown" in t.silent_why({**r, "name": "Ghost Melody"})
    assert t.silent_why({**r, "engine_run_peak": ""}) == "unknown"


def test_a_program_without_a_log_is_not_run(tmp_path):
    w = world(tmp_path, native=sine(0.1), log=False)
    assert t.program_row(w, CAUSE)["status"] == "not_run"


def test_summarize_counts_status_and_spreads_the_gap():
    rows = [
        {"status": "compared", "lane_minus_native_db": -10.0, "silent_why": ""},
        {"status": "compared", "lane_minus_native_db": -20.0, "silent_why": ""},
        {"status": "silent", "lane_minus_native_db": None, "silent_why": "unknown"},
    ]
    s = t.summarize(rows)
    assert s["status"] == {"compared": 2, "silent": 1}
    assert s["lane_minus_native_db"] == {"median": -15.0, "min": -20.0, "max": -10.0}
    assert s["silent_why"] == {"unknown": 1}


def test_main_writes_the_csv_and_filters_the_primary_cause(tmp_path, capsys):
    causes = tmp_path / "causes.csv"
    with causes.open("w", newline="") as fh:
        w = csv.DictWriter(fh, [*CAUSE, "primary"])
        w.writeheader()
        w.writerow({**CAUSE, "primary": "synth_tap"})
        w.writerow({**CAUSE, "entry": "Program/Bank A/Other.ns4p", "primary": "piano"})
    work = world(tmp_path / "W", lane=sine(0.01), host=sine(0.01), native=sine(0.1))
    out = tmp_path / "o.csv"
    assert t.main(["--work", str(work), "--causes", str(causes), "--out", str(out)]) == 0
    rows = list(csv.DictReader(out.open()))
    assert [r["name"] for r in rows] == ["Tap Probe"]
    assert '"programs": 1' in capsys.readouterr().out


def test_plan_tap_adds_the_job_only_for_synth_programs():
    assert p.plan("synth", tap=True) == [("pno-key", "plain"), ("pno-key", "tap")]
    assert p.plan("synth", tap_only=True) == [("pno-key", "tap")]
    assert p.plan("sample", tap_only=True) == [("pno-key", "tap")], "Sample + Analog programs"
    assert p.plan("piano", tap=True) == [("pno-key", "plain")]
    assert p.plan("piano", tap_only=True) == []
    assert p.plan("organ+synth") == [("pno-key", "plain"), ("pno-key", "route")]


def test_tap_lane_is_compared_at_pno2_and_the_cause_says_stand_in():
    assert (
        p.lane_of({"entry": "Program/Bank A/X.ns4p", "engines": "synth"}, "pno-key", "tap")["chip"]
        == "pno2"
    )
    assert "chip" not in p.lane_of(
        {"entry": "Program/Bank A/X.ns4p", "engines": "synth"}, "pno-key"
    )
    assert p.TAP_ENV == {"NS4_LLE_SYNTH_TAP": "1"}
    row = {
        "engine": "synth",
        "scenario": "pno-key",
        "config": "tap",
        "lle_host_audible": True,
        "lle_lane_audible": True,
    }
    assert "unity gain" in p.cause_of(row)
    assert "silent even with the synth tap" in p.cause_of(
        {**row, "lle_host_audible": False, "lle_lane_audible": False}
    )


def test_only_entries_filters_by_primary(tmp_path):
    f = tmp_path / "c.csv"
    f.write_text("entry,primary\nA,synth_tap\nB,piano\n")
    assert tap.only_entries(f, "synth_tap") == {"A"}


def test_a_log_without_the_final_wrote_line_is_not_a_finished_render(tmp_path):
    w = world(tmp_path, native=sine(0.1))
    (w / p.slug(CAUSE["entry"]) / "log_tap.txt").write_text("world: x\n")
    assert t.program_row(w, CAUSE)["status"] == "not_run"


def test_a_silent_held_window_gives_no_rms_and_no_gap(tmp_path):
    lane = np.zeros(48000)
    lane[40000:40100] = 0.5  # audible, but after the held window
    w = world(tmp_path, lane=lane, host=lane, native=sine(0.1))
    r = t.program_row(w, CAUSE)
    assert r["lle_lane_peak_dbfs"] is not None and r["lle_lane_rms_dbfs"] is None
    assert r["lane_minus_native_db"] is None and r["status"] == "audible_no_rms"


def test_job_markers_are_per_tag_and_the_old_done_never_covers_tap(tmp_path):
    assert not p.job_done(tmp_path, "plain")
    (tmp_path / "done").write_text("ok\n")
    assert p.job_done(tmp_path, "plain") and p.job_done(tmp_path, "route")
    assert not p.job_done(tmp_path, "tap")
    (tmp_path / "done_tap").write_text("ok\n")
    assert p.job_done(tmp_path, "tap")


def test_a_native_wav_is_reused_only_for_the_same_renderer_and_backup(tmp_path):
    ns4, bk, out = tmp_path / "ns4", tmp_path / "bank.ns4b", tmp_path / "n.wav"
    ns4.write_text("x")
    bk.write_text("bank one")
    deps = [ns4, bk]
    assert not p.native_current(out, deps)
    out.write_text("w")
    assert not p.native_current(out, deps), "no stamp yet"
    out.with_suffix(".src").write_text(tap.native_stamp(deps))
    assert p.native_current(out, deps)
    bk.write_text("another, older bank")
    assert not p.native_current(out, deps), "same name, different backup"
    assert not p.native_current(out, [ns4, tmp_path / "missing"])


def test_a_failed_native_render_leaves_no_stale_wav_or_stamp(tmp_path):
    import sys

    ns4, out = tmp_path / "ns4", tmp_path / "n.wav"
    ns4.write_text("x")
    out.write_text("old audio")
    out.with_suffix(".src").write_text(tap.native_stamp([ns4]))
    assert p.native_current(out, [ns4])
    assert not p.render_native([sys.executable, "-c", "raise SystemExit(3)"], out, [ns4])
    assert not out.exists() and not out.with_suffix(".src").exists()
    assert not p.native_current(out, [ns4])


def test_a_good_native_render_writes_the_wav_then_the_stamp(tmp_path):
    import sys

    ns4, out = tmp_path / "ns4", tmp_path / "n.wav"
    ns4.write_text("x")
    code = f"open({str(out)!r}, 'w').write('new')"
    assert p.render_native([sys.executable, "-c", code], out, [ns4])
    assert out.read_text() == "new" and p.native_current(out, [ns4])
