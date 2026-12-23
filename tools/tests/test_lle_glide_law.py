from pathlib import Path

import lle_glide_law as g


def test_words_and_units():
    assert g.glide_word(33) == 0xE1000000
    assert g.glide_word(64) == 0
    assert g.semitones(0xE8000000) == -24.0
    assert g.semitones(0x01800000) == 1.5
    assert g.passes(100) == 90


def test_a_geometric_table_is_recovered():
    a, ratio, worst = g.fit_table({i: 0.005 * 1.035**-i for i in range(-63, 64)})
    assert abs(a - 0.005) < 1e-12 and abs(ratio - 1.035) < 1e-12 and worst < 1e-9


def test_command_probe_and_rows():
    cmd = g.command(Path("e"), Path("img"), 5100, 33, 48, 72)
    assert "1900:2:1:0x28B800DC:0xE1000000" in cmd and "5000:72:100" in cmd
    out = "x\nprobe pno2:0xc2716+1: peak 1, last [e8ba38d0]\n"
    assert g.probed_word(out) == 0xE8BA38D0
    assert g.rows(64, 60, 72, (5100, 5200), [-12.0, -11.5]) == ["64,12,90,0.5000"]
