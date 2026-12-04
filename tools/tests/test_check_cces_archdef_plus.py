import os
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_archdef_plus as c  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
NW = [(0x90000, 0x97FFF), (0xB0000, 0xB7FFF), (0xC0000, 0xC3FFF), (0xE0000, 0xE3FFF)]


def seg(core, start, end, width, name):
    return {"core": core, "start": start, "end": end, "width": width, "name": name}


def good_segs():
    out = []
    for core in ("P1", "P2"):
        out.append(seg(core, 0, 0x3FFFF, 32, "SHARC Core MMRs 32-bit (NW)"))
        out.append(seg(core, 0x20000000, 0x200FFFFF, 8, "L2 RAM 8-bit (BW)"))
        out.append(seg(core, 0x08000000, 0x0803FFFF, 32, "L2 RAM 32-bit (NW)"))
        out.append(seg(core, 0x30000000, 0x31143FFF, 8, "System MMRs 8-bit (BW)"))
        for i, (a, b) in enumerate(NW):
            out.append(seg(core, a, b, 32, f"L1 32-bit (NW) Block {i}"))
            for k in range(2):
                out.append(
                    seg(
                        core,
                        0x0A000000 + 0x200000 * k + a,
                        0x0A000000 + 0x200000 * k + b,
                        32,
                        f"MP SHARC{k} L1 32-bit (NW) Block {i}",
                    )
                )
                lo = 0x28000000 + 0x800000 * k + 4 * a
                out.append(
                    seg(
                        core,
                        lo,
                        lo + 4 * (b + 1 - a) - 1,
                        8,
                        f"MP SHARC{k} L1 8-bit (BW) Block {i}",
                    )
                )
    return out


def good_model():
    return {
        "iop_words": 0x40000,
        "sram": (0x90000, 0x100000),
        "l2_base": 0x20000000,
        "l2_bytes": 0x100000,
        "sdram_base": 0x08000000,
        "sdram_words": 0x40000,
        "sdram_loader": 0x20000000,
        "dma_base": 0x0A000000,
        "aliases": [0x282C0380, 0x28AC0380],
        "mmr": {0x3108D008: "x.rs", 0x31044000: "y.rs"},
    }


def diffs(fn, *args):
    r = c.Report()
    fn(r, *args)
    return [line for s, line in r.rows if s == "DIFF"]


def test_a_consistent_map_has_no_differences():
    assert diffs(c.check_21571_map, good_segs(), good_model()) == []


@pytest.mark.parametrize(
    "key,value",
    [
        ("l2_base", 0x20100000),
        ("l2_bytes", 0x80000),
        ("sdram_base", 0x08040000),
        ("sdram_words", 0x20000),
        ("sdram_loader", 0x20001000),
        ("iop_words", 0x20000),
        ("dma_base", 0x0A100000),
        ("sram", (0xA0000, 0x100000)),
        ("aliases", [0x282C0380, 0x29000000]),
        ("mmr", {0x32000000: "z.rs"}),
    ],
)
def test_a_wrong_model_constant_is_reported(key, value):
    m = good_model()
    m[key] = value
    assert diffs(c.check_21571_map, good_segs(), m)


def test_an_alias_formula_break_or_core_mismatch_is_reported():
    segs = good_segs()
    for s in segs:
        if s["core"] == "P2" and s["name"] == "MP SHARC1 L1 8-bit (BW) Block 1":
            s["start"] += 0x1000
    assert diffs(c.check_21571_map, segs, good_model())


def fields(extra=None):
    f = {}
    for parent, name, bit in [
        ("STKYX", "PCFL", 21),
        ("STKYX", "PCEM", 22),
        ("STKYX", "SSOV", 23),
        ("STKYX", "SSEM", 24),
        ("STKYX", "LSOV", 25),
        ("STKYX", "LSEM", 26),
        ("MODE1", "NESTM", 11),
        ("MODE1", "IRPTEN", 12),
        ("MODE2", "TIMEN", 5),
        ("MODE1", "PEYEN", 21),
        ("IRPTL", "IRPTL_P1I", 12),
    ]:
        f[(parent, name)] = (bit, 1)
    for reg in ("ASTATX", "ASTATY"):
        for b in [*range(0, 15), 18, *range(24, 32)]:
            f[(reg, f"b{b}")] = (b, 1)
    for reg, bs in (
        ("STKYX", [0, 1, 2, 5, 6, 7, 8, 9, 17, 18, 19, 20]),
        ("STKYY", [0, 1, 2, 5, 6, 7, 8, 9, 17, 18, 19, 20]),
    ):
        for b in bs:
            f[(reg, f"s{b}")] = (b, 1)
    f.update(extra or {})
    return f


def core_model():
    bits = {
        n: 1 << f[0]
        for (p, n), f in fields().items()
        if p in ("STKYX", "MODE1", "MODE2")
        and n in ("PCFL", "PCEM", "SSOV", "SSEM", "LSOV", "LSEM", "NESTM", "IRPTEN", "TIMEN")
    }
    bits["MMASK_RESET"] = bits["MODE1_PEYEN"] = 1 << 21
    return {
        "bits": bits,
        "spihi": 12,
        "masks": {
            "astat_extra": 0x1F << 6 | 0xFF00_0000,
            "stky": [0x3E7 | 0x1E_0000, 0x3E7 | 0x6_0000],
        },
    }


def test_consistent_core_register_bits_have_no_differences():
    assert diffs(c.check_core_regs, fields(), fields(), core_model(), {"PCSTK": 26}) == []


def test_a_wrong_status_bit_is_reported():
    m = core_model()
    m["bits"]["IRPTEN"] = 1 << 13
    assert diffs(c.check_core_regs, fields(), fields(), m, {"PCSTK": 26})
    m = core_model()
    m["spihi"] = 13
    assert diffs(c.check_core_regs, fields(), fields(), m, {"PCSTK": 26})


def test_a_stored_bit_the_sharc_plus_xml_does_not_define_is_reported():
    m = core_model()
    m["masks"]["stky"][0] |= 1 << 3  # AS-sticky is not a STKYX field
    assert diffs(c.check_core_regs, fields(), fields(), m, {"PCSTK": 26})
    m = core_model()
    m["masks"]["astat_extra"] |= 1 << 16  # not an ASTAT field
    assert diffs(c.check_core_regs, fields(), fields(), m, {"PCSTK": 26})


def iop():
    return {
        "IISPI": (0x1080, {}),
        "IMSPI": (0x1081, {}),
        "CSPI": (0x1082, {}),
        "CPSPI": (0x1083, {}),
        "SPIDMAC": (
            0x1084,
            {"SPIDEN": (0, 1), "SPIRCV": (1, 1), "INTEN": (2, 1), "SPIDMAS": (15, 1)},
        ),
        "DMAC0": (0x180B, {"DMAC0_DEN": (0, 1)}),
        "CPEP0": (0x1826, {}),
        "SRU_CLK0": (0x2430, {"SPORT0_CLK_I": (0, 5), "SPORT1_CLK_I": (5, 5)}),
    }


def iop_model():
    return {
        "spi": {
            "IISPI": 0x1080,
            "IMSPI": 0x1081,
            "CSPI": 0x1082,
            "CPSPI": 0x1083,
            "SPIDMAC": 0x1084,
            "DEN": 1,
            "RCV": 2,
            "INTEN": 4,
            "DMAS": 1 << 15,
        },
        "epchain": {"DMAC0": 0x180B, "CPEP0": 0x1826, "DEN": 1},
        "sru": [("SRU_CLK0", 0x2430, [("SPORT0_CLK_I", 0, 4), ("SPORT1_CLK_I", 5, 9)])],
    }


def test_consistent_iop_fields_have_no_differences():
    assert diffs(c.check_iop, iop(), iop_model()) == []


def test_wrong_iop_constants_and_sru_fields_are_reported():
    m = iop_model()
    m["spi"]["DMAS"] = 1 << 14
    assert diffs(c.check_iop, iop(), m)
    m = iop_model()
    m["sru"] = [("SRU_CLK0", 0x2431, [("SPORT0_CLK_I", 0, 4), ("SPORT1_CLK_I", 5, 9)])]
    assert diffs(c.check_iop, iop(), m)
    m = iop_model()
    m["sru"] = [("SRU_CLK0", 0x2430, [("SPORT0_CLK_I", 0, 4), ("SPORT1_CLK_I", 5, 8)])]
    assert diffs(c.check_iop, iop(), m)
    m = iop_model()
    m["sru"] = [("SRU_CLK0", 0x2430, [("SPORT0_CLK_I", 0, 4)])]  # an XML field the model lacks
    assert diffs(c.check_iop, iop(), m)


def test_system_register_addresses_must_resolve():
    addrs = {0x3108D008: "CGU0_STAT", 0x31044004: "SPI2_CTL"}
    assert diffs(c.check_mmr, addrs, {0x3108D008: "a", 0x31044000: "b"}) == []
    assert diffs(c.check_mmr, addrs, {0x3108D00C: "a"})
    assert diffs(c.check_mmr, {0x31045000: "SPI2_CTL"}, {0x31044000: "b"})


def test_parsers_read_the_xml_attributes():
    seg_xml = (
        '<memory-segment core="P1" start="0x20000000" end="0x200FFFFF" width="0x08" '
        'name="L2 RAM 8-bit (BW)" />'
    )
    assert c.parse_segments(seg_xml)[0]["end"] == 0x200FFFFF
    core = '<register name="PCSTK.ISINT" parent="PCSTK" bit-position="25" bit-size="1"/>'
    assert c.parse_core_regs(core)[1][("PCSTK", "ISINT")] == (25, 1)
    ext = (
        '<register name="X" read-address="0x1084" bit-size="32"/>'
        '<register name="F" parent="X" bit-position="15" bit-size="1"/>'
    )
    assert c.parse_iop_fields(ext) == {"X": (0x1084, {"F": (15, 1)})}


def test_the_rust_readers_understand_the_model_sources():
    assert c.rust_const("pub const BASE: u32 = 0x2000_0000;", "BASE") == 0x20000000
    assert c.rust_const("pub(super) const PCEM: u32 = 1 << 22;", "PCEM") == 1 << 22
    assert c.rust_range("const R: std::ops::Range<u32> = 0x9_0000..0x10_0000;", "R") == (
        0x90000,
        0x100000,
    )
    assert c.rust_expr("0x1F << 6 | 0xFF00_0000") == 0x1F << 6 | 0xFF00_0000
    sru = (
        'RegDef { name: "R", addr: 0x2430, reset: 0, source: 0, fields: &[ '
        'Field { name: "A", lo: 0, hi: 4 }, ] },'
    )
    assert c.rust_sru(sru) == [("R", 0x2430, [("A", 0, 4)])]


def test_mutating_the_model_source_is_caught_on_the_real_xml(tmp_path):
    if not (Path(c.DEFAULT_CCES) / c.ARCHDEF / "ADSP-21571-memory.xml").exists():
        pytest.skip("CCES not installed")
    root = tmp_path / "root"
    for f in [*c.FILES.values(), *c.MMR_FILES, *c.ALIAS_FILES]:
        dst = root / f
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text((ROOT / f).read_text(encoding="utf-8"), encoding="utf-8")
    assert c.run(Path(c.DEFAULT_CCES), root).diffs == 0
    l2 = root / c.FILES["l2"]
    l2.write_text(l2.read_text(encoding="utf-8").replace("0x10_0000", "0x8_0000"), encoding="utf-8")
    assert c.run(Path(c.DEFAULT_CCES), root).diffs > 0


def test_the_real_model_agrees_with_the_real_archdef():
    if not (Path(c.DEFAULT_CCES) / c.ARCHDEF / "ADSP-21571-memory.xml").exists():
        pytest.skip("CCES not installed")
    out = subprocess.run(
        [sys.executable, str(ROOT / "tools" / "check_cces_archdef_plus.py")],
        capture_output=True,
        text=True,
    )
    assert out.returncode == 0, out.stdout[-2000:]
    assert "DIFF" not in out.stdout.replace("0 DIFF", "")
