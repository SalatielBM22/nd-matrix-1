import json
import struct

import census_tap_gap as c
import numpy as np

R = 48000


def wavf(x: np.ndarray, rate: int = R) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def tone(amp: float) -> np.ndarray:
    t = np.arange(R // 2) / R
    return amp * np.sin(2 * np.pi * 220.0 * t)


def chain_rec(entry: str, **chips) -> dict:
    return {
        "entry": entry,
        "chips": list(chips),
        "audio": None,
        "census": {"chips": {k: {"peak": v} for k, v in chips.items()}, "smp": None},
    }


def test_file_stem_matches_the_render_script():
    assert c.file_stem("Program/Bank A/12dB Sweep.ns4p") == "Bank_A__12dB_Sweep"


def test_native_levels_held_window_rms_of_a_sine():
    n = c.native_levels(tone(0.5), R)
    assert abs(n["peak"] - 0.5) < 1e-3
    assert abs(n["held_rms_db"] - c.db(0.5 / 2**0.5)) < 0.1


def test_held_peak_ignores_a_louder_release():
    x = tone(0.1)
    x[int(0.3 * R) :] = tone(0.5)[int(0.3 * R) :]
    n = c.native_levels(x, R)
    assert abs(n["peak"] - 0.5) < 1e-3
    assert abs(n["held_peak_db"] - c.db(0.1)) < 0.2


def test_a_measured_silent_smp_tap_is_kept_at_the_floor():
    rec = chain_rec("e")
    rec["census"]["smp"] = {"kind": "silent", "peak_dbfs": None}
    assert c.taps_of(rec)["smp"] < c.SILENT_DB
    rec["census"]["smp"] = None
    assert "smp" not in c.taps_of(rec)


def test_native_levels_of_silence():
    n = c.native_levels(np.zeros(R // 2), R)
    assert n["onset_s"] is None and n["held_rms_db"] is None and n["peak_db"] < c.SILENT_DB


def test_taps_are_in_dac_terms_and_smp_is_kept():
    rec = chain_rec("e", PNO1=0.25)
    rec["census"]["smp"] = {"peak_dbfs": -20.0}
    rec["audio"] = {"sy": {"peak": 0.1}}
    t = c.taps_of(rec)
    assert abs(t["pno1"] - (c.db(0.25) + 6.0206)) < 1e-3
    assert t["smp"] == -20.0
    assert abs(t["sy"] - (c.db(0.1) + 6.0206)) < 1e-3


def test_pick_tap_prefers_the_loudest_audible_engine():
    taps = {"pno1": -10.0, "pno2": -20.0}
    assert c.pick_tap(taps, {"organ": True, "synth": True}, ["organ", "synth"]) == "pno1"
    assert c.pick_tap(taps, {"organ": False, "synth": True}, ["synth"]) == "pno2"
    assert c.pick_tap({}, {"organ": True}, ["organ"]) is None


def test_flags_silent_clipped_and_missing_tap():
    quiet = {"peak": 0.0, "peak_db": -240.0}
    loud = {"peak": 1.0, "peak_db": 0.0}
    assert "native_silent" in c.flags_of(quiet, -20.0, "pno1", True)
    assert "native_clipped" in c.flags_of(loud, -20.0, "pno1", True)
    assert "no_tap" in c.flags_of(loud, None, None, True)
    assert "no_tap" not in c.flags_of(loud, None, None, False)
    assert "tap_silent" in c.flags_of(loud, -120.0, "pno1", True)
    assert "tap_clipped" in c.flags_of(loud, 0.5, "pno1", True)
    assert "tap_clipped" not in c.flags_of(loud, 0.5, "pno2", True)


def test_residual_removes_the_median_of_each_kind_and_marks_far_ones():
    rows = [
        {"tap": "smp", "tap_db": -20.0 + g, "native_held_peak_db": -20.0, "flags": []}
        for g in (0.0, 1.0, 2.0, 12.0)
    ]
    c.add_residuals(rows)
    assert rows[1]["kind_median_db"] == 1.5
    assert "far" in rows[3]["flags"] and "far" not in rows[0]["flags"]


def test_rank_puts_hard_flags_first_then_largest_residual():
    a = {"flags": [], "resid_db": 9.0}
    b = {"flags": [], "resid_db": -12.0}
    z = {"flags": ["tap_silent"], "resid_db": None}
    assert sorted([a, b, z], key=c.rank_key) == [z, b, a]


def test_build_end_to_end_and_main(tmp_path):
    chain = [chain_rec("Program/Bank A/One.ns4p", PNO1=0.25)]
    (tmp_path / "Bank_A__One.wav").write_bytes(wavf(tone(0.5)))
    ex = {"Program/Bank A/One.ns4p": {"audible": {"organ": True}, "arp": False}}
    rows = c.build(chain, ex, tmp_path)
    assert len(rows) == 1 and rows[0]["tap"] == "pno1"
    assert abs(rows[0]["gap_db"] - (c.db(0.25) + 6.0206 - c.db(0.5))) < 0.2
    cj, ej = tmp_path / "c.jsonl", tmp_path / "e.jsonl"
    cj.write_text(json.dumps(chain[0]) + "\n")
    ej.write_text(json.dumps({"entry": "Program/Bank A/One.ns4p", **ex["Program/Bank A/One.ns4p"]}))
    out = tmp_path / "o.csv"
    assert c.main(["--chain", str(cj), "--expect", str(ej), "--wav-dir", str(tmp_path),
                   "--csv", str(out), "--md", str(tmp_path / "o.md")]) == 0  # fmt: skip
    assert out.read_text().startswith("entry,engines,tap")
