"""`tools/fx_tone_rows.py`: tone stack installs from a boot script and the unit rate check."""

import fx_tone_rows as t
import pytest


@pytest.fixture(scope="module")
def rows():
    return t.fit_rows()


def script(words: dict[int, int]) -> str:
    return "".join(f"0 0x{a:x} 0x{w:08x}\n" for a, w in words.items())


def test_installs_lists_the_routines_by_address_with_their_frames():
    words = t.words_of(script({0xC1AB9: 0x124D68, 0xC1AA1: 0x124E0B, 0xC1AA2: 0x12500A}))
    assert t.installs(words) == [(0xC1AA1, 0x124E0B, 4), (0xC1AB9, 0x124D68, 2)]


def test_the_last_write_to_a_word_wins():
    assert t.words_of("0 0x10 0x1\n0 0x10 0x2\n") == {0x10: 2}


def test_unit_contexts_tell_piano_from_synth_by_the_neutral_treble_pole(rows):
    piano = t.samples(rows, "kAmpTreble", -28, "piano")[0]
    synth = t.samples(rows, "kAmpTreble", -28, "synth")[0]
    assert piano != synth
    words = {0x20: piano, 0x10: synth, 0x30: 0x3F800000}
    assert t.unit_contexts(words, rows) == [(0x10, "synth"), (0x20, "piano")]


def test_an_unknown_parameter_is_an_error(rows):
    with pytest.raises(KeyError):
        t.samples(rows, "kAmpNope", -28, "piano")


def test_the_synth_words_are_the_piano_response_at_twice_the_frame_rate(rows):
    table = {(knob, v): (double, single) for knob, v, double, single in t.rate_table(rows)}
    for knob in ("bass", "treble"):
        for v in (60, -60):
            double, single = table[knob, v]
            assert double < 0.2, (knob, v, double)
            assert single > 3.0, (knob, v, single)
    assert table["mid", 60][0] < 0.3
    assert table["mid", -60][0] < 1.2
    assert table["mid", 60][1] > 5.0


def test_rows_command_prints_installs_and_contexts(tmp_path, capsys, rows):
    synth = t.samples(rows, "kAmpTreble", -28, "synth")[0]
    for name in t.SCRIPTS:
        (tmp_path / f"{name}.script").write_text(script({0x100: 0x124497, 0x200: synth}))
    assert t.main(["rows", str(tmp_path)]) == 0
    out = capsys.readouterr().out
    assert "fx_core2 0x100 installs 0x124497 (4 frames)" in out
    assert "pno_core1 0x200 holds the synth treble pole" in out


def test_rate_command_prints_one_line_per_case(capsys):
    assert t.main(["rate"]) == 0
    assert len(capsys.readouterr().out.splitlines()) == 1 + len(t.RATE_CASES)


def test_the_four_frame_routine_is_the_closer_one_where_bass_and_mid_are_cut(rows):
    two, four = (t.chain_error(rows, (-60, -60, 0), frames) for frames in (2, 4))
    assert two > 15.0, two
    assert four < 1.0, four


def test_both_routines_give_the_response_of_the_recurrence_when_mid_is_neutral(rows):
    for hz in (100, 4000):
        two, four = (
            t.magnitude_db(t.tone_impulse(rows, "piano", (60, 0, 0), f, 12000), hz, t.FRAME_RATE)
            for f in (2, 4)
        )
        assert two == pytest.approx(four, abs=1e-6)
        expect = t.response_db(rows, "piano", "bass", 60, hz, t.FRAME_RATE)
        assert two == pytest.approx(expect, abs=0.05)
