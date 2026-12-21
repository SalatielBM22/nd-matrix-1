"""ADSP-21573 peripheral probes (`sharc-seq/gen_periph_probe.py`, `periph_probe.py`).

No simulator: the generator output, the driver command lines and the committed dump are checked."""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SEQ = os.path.join(HERE, "..", "..", "docs", "research", "sharc-seq")
sys.path.insert(0, SEQ)

import gen_periph_probe as gp  # noqa: E402
import periph_probe as pp  # noqa: E402


def test_generator_names_every_output_word_and_ends_with_the_marker(tmp_path):
    g = gp.build()
    n = g.finish(str(tmp_path))
    meta = json.load(open(tmp_path / "periph.json"))
    assert meta["n_words"] == n == len(g.names) + 1
    asm = (tmp_path / "periph.asm").read_text()
    assert "r0 = 0xD0E5;" in asm and "_probe_exit:" in asm
    assert ".var _out[%d];" % n in asm, "the output array is as long as the name list"
    assert "probe.:" in asm, "SHARC+ C symbol"


def test_addresses_are_the_21573_system_mmrs(tmp_path):
    asm = "\n".join(gp.build().asm)
    for a in (
        "0x3108945C",
        "0x31089A28",
        "0x310A7030",
        "0x3108A7E0",
        "0x3108D008",
        "0x3108C06C",
        "0x20004000",
    ):
        assert a in asm, a


def test_every_probe_group_is_present_including_p7_spi2():
    names = gp.build().names
    for prefix in ("p1.", "p2.", "p3.", "p4a.", "p4b.", "p5.", "p5b.", "p6.", "p7.", "p8."):
        assert any(n.startswith(prefix) for n in names), prefix


def test_driver_runs_sim_run_on_the_21573_target():
    cmd = pp.run_command("x.dxe", 333, "out.txt")
    assert (
        cmd[-4:] == ["--target", "21573", "--output", "out.txt"] and "333" in cmd and "x.dxe" in cmd
    )


def test_named_pairs_words_with_names():
    assert pp.named(["a", "b"], ["0x00000001", "0x0000000A"]) == [("a", 1), ("b", 10)]


def test_committed_dump_matches_the_generator_and_ends_with_the_marker():
    names = json.load(open(os.path.join(SEQ, "periph_names.json")))["names"]
    assert names == gp.build().names
    words = open(os.path.join(SEQ, "periph_measured.txt")).read().split()
    assert len(words) == len(names) + 1 and int(words[-1], 16) == 0xD0E5
    got = dict(pp.named(names, words))
    assert got["p6.SSR87_readback"] == 48
    # P7: the sibling simulator has no SPI model; SPI2 offsets read a constant 1 and ignore writes
    assert got["p7.reset.spi2.CTL"] == got["p7.init.spi2.CTL"] == got["p7.rwc_readback_5a"] == 1
    assert got["p7.reset.spi1.CTL"] == got["p7.ctl.spi1_readback"] == 0
    assert got["p5b.dst8"] == 0x2008, "row 2 of the 2D unit starts at last element + YMOD"


def _dump():
    names = json.load(open(os.path.join(SEQ, "periph_names.json")))["names"]
    words = open(os.path.join(SEQ, "periph_measured.txt")).read().split()
    return dict(pp.named(names, words))


def test_descriptor_fetch_is_one_plus_ndsize_words_in_list_mode():
    """P4c: DSCPTR_CUR ends 4 * (1 + NDSIZE) bytes in; the fifth word is read only at NDSIZE = 4."""
    got = _dump()
    assert got["p4c.chain2.src.DSCPTR_CUR"] - 0x2000A000 == 4 * 3
    assert got["p4c.chain3.src.DSCPTR_CUR"] - 0x2000A000 == 4 * 4
    assert got["p4c.chain3.src.XMOD"] == 4, "word 5 (poison) is not fetched at NDSIZE = 3"
    assert got["p4c.chain4.src.DSCPTR_CUR"] - 0x2000A000 == 4 * 5
    assert got["p4c.chain4.src.XMOD"] == 8, "word 5 is the XMOD at NDSIZE = 4"


def test_single_descriptor_list_unit_copies_and_keeps_en():
    got = _dump()
    assert got["p4c.single3.dst0"] == 0xC0DE0300 and got["p4c.single3.dst1"] == 0xC0DE0301
    assert got["p4c.single3.dst.ADDR_CUR"] == 0x20008008 and got["p4c.single3.dst.CFG"] == 0x223
    assert got["p4c.int3.dst.STAT"] & 1 == 1, "CFG.INT from the descriptor sets IRQDONE"
