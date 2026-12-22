"""Tests for tools/fx_input_path.py (script and dump parsing, no oracle needed)."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fx_input_path as t  # noqa: E402


def test_float_bits_round_trip():
    assert t.f32_bits(0.25) == 0x3E800000
    assert t.bits_f32(0x3E3F1412) == t.bits_f32(t.f32_bits(0.1866))
    assert abs(t.bits_f32(0x3E3F1412) - 0.1866) < 1e-7


def test_script_lines_poke_every_pass():
    text = t.script_lines(2, [(0xC0234, 0.25), (0xB6518, 1.0)])
    assert text.splitlines() == [
        f"0 {0xC0234} {0x3E800000}",
        f"0 {0xB6518} {0x3F800000}",
        f"1 {0xC0234} {0x3E800000}",
        f"1 {0xB6518} {0x3F800000}",
    ]


def test_parse_dump_reads_hex_words_by_address():
    got = t.parse_dump("booted\nDM(0xc04d8..): bd3ec000 80000000\nDM(0xc0430..): 40000000\n")
    assert got == {0xC04D8: [0xBD3EC000, 0x80000000], 0xC0430: [0x40000000]}


def test_gain_is_the_output_over_the_input():
    assert abs(t.gain(-0.04655, 0.25) + 0.1862) < 1e-9


def test_interp_patterns_poke_both_smp_frames_and_the_master_level():
    pokes = dict(t.interp_pokes("nyquist", 0.25))
    assert [pokes[w] for w in t.SMP_WORDS] == [0.25, 0.25, -0.25, -0.25]
    assert pokes[t.MASTER_LEVEL] == 1.0
    assert len(t.interp_pokes("dc", 0.5)) == 5


def test_interp_prints_input_and_output_of_every_pattern(monkeypatch, capsys):
    one = t.f32_bits(1.0)

    def fake(exe, image, passes, pokes, dumps):
        return {addr: [one] * n for addr, n in dumps}

    monkeypatch.setattr(t, "run", fake)
    assert t.main(["img", "interp"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert [line.split()[:2] for line in lines] == [
        ["dc", "in"],
        ["dc", "out"],
        ["nyquist", "in"],
        ["nyquist", "out"],
    ]
    assert len(lines[1].split()) == 10


def test_ungated_pokes_are_four_distinct_words_and_the_master():
    assert t.ungated_pokes(t.UNGATED_WORDS[0x68], 0.5) == [
        (0xC0224, 0.5),
        (0xC0225, 1.0),
        (0xC0226, 1.5),
        (0xC0227, 2.0),
        (t.MASTER_LEVEL, 1.0),
    ]


def test_ungated_words_are_the_strip_offsets_of_the_first_buffer_set():
    assert all(addr == t.PNO_WORDS[0] + off for off, addr in t.UNGATED_WORDS.items())
