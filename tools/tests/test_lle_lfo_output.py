from pathlib import Path

import lle_lfo_output as lfo


def test_command_probe_and_row():
    cmd = lfo.command(Path("e"), Path("img"), 0x40000000)
    assert "3000:2:1:0x28B00320:0x40000000" in cmd and "pno2:0xC1E37:1" in cmd
    out = "x\nprobe pno2:0xc1e37+1: peak 0, last [3fffe540]\n"
    assert lfo.probed_word(out) == 0x3FFFE540
    assert lfo.row(0x40000000, 0x3FFFE540) == "40000000,3fffe540"
