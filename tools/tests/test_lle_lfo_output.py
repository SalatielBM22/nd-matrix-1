from pathlib import Path

import lle_lfo_output as lfo
import pytest


def probes(wave: str) -> str:
    return (
        f"x\nprobe pno2:0xc13a6+1: peak 0, last [{wave}]\n"
        "probe pno2:0xc1e37+1: peak 0, last [3fffe540]\n"
    )


def test_command_probe_and_row():
    cmd = lfo.command(Path("e"), Path("img"), 0x40000000)
    assert "3000:2:1:0x28B00320:0x40000000" in cmd and "pno2:0xC13A6:1" in cmd
    assert lfo.triangle_word(probes("0012538c")) == 0x3FFFE540
    assert lfo.row(0x40000000, 0x3FFFE540) == "40000000,3fffe540"


def test_another_wave_is_refused():
    with pytest.raises(ValueError, match="not the triangle"):
        lfo.triangle_word(probes("001253a7"))
