"""Tests for tools/synth_filter_links.py (pure helpers; the oracle runs need the local image)."""

import struct

import synth_filter_links as m


def test_res_word_is_the_arm_float() -> None:
    assert struct.unpack("<f", struct.pack("<I", m.res_word(0)))[0] == -0.5
    assert abs(struct.unpack("<f", struct.pack("<I", m.res_word(127)))[0] - 0.5) < 1e-6


def test_position_splits_index_and_fraction() -> None:
    assert m.position(0x40000000) == 64.0
    assert abs(m.position(0x40218223) - 64.131) < 1e-3


def test_transient_at_60_passes_is_the_old_law() -> None:
    # 128 (1 - 0.995^60) = 33.25: the "64 + 33.25 w" law is the pass-59 transient
    assert abs(m.POSITION_SPAN * (1 - m.SMOOTHER_POLE**60) - 33.25) < 0.01
    for knob, word in ((0, 0x2F6070C0), (64, 0x40218223), (127, 0x509F8F40)):
        assert abs(m.position_after(knob, 59) - m.position(word)) < 0.01


def test_settled_position_is_128_knob_over_127() -> None:
    assert m.settled_position(0) == 0.0
    assert abs(m.settled_position(127) - 128.0) < 1e-9
    assert abs(m.settled_position(64) - 64.504) < 1e-3


def test_model_matches_recorded_oracle_runs() -> None:
    # recorded `res` run of the ORG core 2 pass, note 60 (n = pass index)
    recorded = {
        (0, 99): 38.77,
        (0, 1499): 0.04,
        (32, 1499): 32.27,
        (64, 599): 64.48,
        (107, 299): 98.10,
        (127, 1499): 127.96,
    }
    for (knob, n), want in recorded.items():
        assert abs(m.position_after(knob, n) - want) < 0.02, (knob, n)


def test_slot_pokes_cover_every_slot() -> None:
    args = m.slot_pokes(0x12566E, 44)
    assert len(args) == 2 * m.SLOTS
    assert args[1] == "44:0xc0b8c=0x12566e"
    assert args[-1] == f"44:{0xC0B8C + 38 * 15:#x}=0x12566e"


def test_count_calls_reads_the_trace_report() -> None:
    text = "\n".join(
        [
            "booted 100000 steps, pc 0x125de0",
            "pass 0: 4309 steps, back in the poll loop",
            "pass 1: 4396 steps, back in the poll loop",
            "  trace pc 12566e R 0 1",
            "  trace pc 12566e R 0 2",
            "  trace pc 125913 R 0 3",
        ]
    )
    got = m.count_calls(text, 0x12566E)
    assert got[0] == (4309, 0)
    assert got[1] == (4396, 2)


def test_calls_command_traces_the_stage_entry() -> None:
    cmd = m.calls_command("sharc-org", "img.bin", "flat.script", 0x1253BD, 60)
    assert cmd[0] == "sharc-org"
    assert "0x1253bd:0x1253bd:100000" in cmd
    assert cmd.count("--msg") == m.SLOTS


def test_write_csv_skips_without_a_path_and_writes_rows(tmp_path) -> None:  # noqa: ANN001
    m.write_csv(None, ["a"], [[1]])
    out = tmp_path / "x.csv"
    m.write_csv(str(out), ["a", "b"], [[1, 2], [3, 4]])
    assert out.read_text("utf-8").splitlines() == ["a,b", "1,2", "3,4"]


def test_step_model_equals_the_recorded_oracle_words_bit_for_bit() -> None:
    import csv
    from pathlib import Path

    path = Path(__file__).resolve().parents[2] / "docs/research/data/synth-res-step.csv"
    rows = list(csv.DictReader(path.open(encoding="utf-8")))
    assert len(rows) == 1800
    for first, second in m.STEP_CASES:
        want = [
            (int(r["oracle_w9"], 16), int(r["oracle_word"], 16))
            for r in rows
            if (int(r["first"]), int(r["second"])) == (first, second)
        ]
        got = m.step_model_words(first, second, m.STEP_AT, m.STEP_PASSES)
        assert got == want
        pos = m.step_model(first, second, m.STEP_AT, m.STEP_PASSES)
        assert pos == [m.position(w) for _, w in want]


def test_float32_round_to_nearest_does_not_reproduce_the_register_form() -> None:
    t = m.f32(m.knob_float(20))
    w = 0.0
    wrong = 0
    for n in range(50):
        w = m.f32(m.f32(w * m.f32(m.SMOOTHER_POLE)) + m.f32(t * m.f32(m.SMOOTHER_GAIN)))
        wrong += struct_bits(w) != struct_bits(m.step_model_words(20, 20, 0, 50)[n][0])
    assert wrong > 5


def struct_bits(x: float) -> int:
    import struct

    return struct.unpack("<I", struct.pack("<f", x))[0]


def test_round_bits_and_w28_word_round_to_nearest_even() -> None:
    from fractions import Fraction

    assert m.round_bits(Fraction(1) + Fraction(1, 2**32), 32) == 1
    assert m.round_bits(Fraction(1) + Fraction(3, 2**32), 32) == 1 + Fraction(1, 2**30)
    assert m.round_bits(Fraction(0), 32) == 0
    assert m.w28_word(0.0) == 0x40000000
    # (w + 0.5) * 2^31 for w = 2^-32 is half a word: ties to even keeps 0x40000000
    assert m.w28_word(2.0**-32) == 0x40000000
    assert m.w28_word(3 * 2.0**-32) == 0x40000002


def test_truncation_rounds_toward_zero_and_keeps_exact_values() -> None:
    assert m.trunc_f32(0.5) == 0.5
    for x in (0.1 + 1e-12, -(0.1 + 1e-12)):
        assert abs(m.trunc_f32(x)) <= abs(x)
