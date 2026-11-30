import os
import sys
from pathlib import Path

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_archdef as c  # noqa: E402

XML = """<cces-memory-xml><memory-translation>
<alias-set><range start="0x00000000" end="0x0003FFFF" width="32" /></alias-set>
<alias-set>
<range start="0x00100000" end="0x0013FFFF" width="16" />
<range start="0x00080000" end="0x0009FFFF" width="32" />
<range start="0x00080000" end="0x00095554" width="48" />
</alias-set>
<alias-set>
<range start="0x00140000" end="0x0017FFFF" width="16" />
<range start="0x000A0000" end="0x000BFFFF" width="32" />
</alias-set>
<alias-set><range start="0x00200000" end="0x0FFFFFFF" width="32" /></alias-set>
</memory-translation></cces-memory-xml>"""
MEMORY = (
    "const SRAM_WORDS: std::ops::Range<u32> = 0x9_0000..0xC_0000;\n"
    "const SHORT_WORDS: std::ops::Range<u32> = 0x10_0000..0x18_0000;\n"
)
ISA = "pub const ISA_BASE: u32 = 0x8_C000;\n"
SDRAM = "pub const BASE: u32 = 0x0800_0000;\npub const WORDS: u32 = 0x4_0000;\n"
MOD = "const IOP_WORDS: usize = 0x4_0000;\n"


def test_alias_sets_are_parsed_with_their_widths():
    sets = c.parse_alias_sets(XML)
    assert len(sets) == 4
    assert {"start": 0x80000, "end": 0x95554, "width": 48} in sets[1]


def test_a_consistent_model_has_no_differences():
    assert c.check(XML, MEMORY, ISA, SDRAM, MOD) == []


@pytest.mark.parametrize(
    "memory,isa,sdram,mod,needle",
    [
        (MEMORY.replace("0xC_0000", "0xD_0000"), ISA, SDRAM, MOD, "SRAM_WORDS"),
        (MEMORY.replace("0x18_0000", "0x20_0000"), ISA, SDRAM, MOD, "short-word"),
        (MEMORY, ISA.replace("0x8_C000", "0x9_6000"), SDRAM, MOD, "ISA_BASE"),
        (MEMORY, ISA, SDRAM.replace("0x0800_0000", "0x1000_0000"), MOD, "external"),
        (MEMORY, ISA, SDRAM, MOD.replace("0x4_0000", "0x2_0000"), "IOP"),
    ],
)
def test_each_wrong_constant_is_reported(memory, isa, sdram, mod, needle):
    bad = c.check(XML, memory, isa, sdram, mod)
    assert len(bad) == 1 and needle in bad[0]


def test_a_missing_constant_is_an_error():
    with pytest.raises(ValueError):
        c.check(XML, "", ISA, SDRAM, MOD)


@pytest.mark.skipif(
    not (Path(c.DEFAULT_CCES) / c.MEMORY_XML).exists() and "NS4_CCES" not in os.environ,
    reason="CCES not installed",
)
def test_the_real_model_agrees_with_the_cces_archdef():
    assert c.main([]) == 0


CORE_XML = """<core>
<register name="TCOUNT"  type="REG_TYPE_UNIV" bit-size="32" group="Timers" index="0x6F" />
<register name="LADDR" type="REG_TYPE_UNIV" bit-size="32" index="0x66" compiler-id="101" />
<register name="R3" type="REG_TYPE_UNIV" bit-size="32" index="0x03" />
<register name="ASTATX" type="REG_TYPE_UNIV" bit-size="32" index="0x76" />
<register name="FOO" type="REG_TYPE_IOP" bit-size="32" index="0x10" />
</core>"""
REGS = """
pub(super) const SYS6: [&str; 16] = ["FADDR", "DADDR", "?", "PC", "PCSTK", "PCSTKP", "LADDR",
    "CURLCNTR", "LCNTR", "EMUCLK", "EMUCLK2", "PX", "PX1", "PX2", "TPERIOD", "TCOUNT"];
pub(super) const SYS7: [&str; 16] = ["USTAT1", "USTAT2", "MODE1", "MMASK", "MODE2", "FLAGS",
    "ASTATx", "ASTATy", "STKYx", "STKYy", "IRPTL", "IMASK", "IMASKP", "LIRPTL", "USTAT3", "USTAT4"];
pub(super) const UREG_GROUPS: [&str; 6] = ["R", "I", "M", "L", "B", "S"];
"""


def test_only_universal_registers_are_read_from_the_core_xml():
    assert c.parse_universal_registers(CORE_XML) == {
        0x6F: "TCOUNT",
        0x66: "LADDR",
        0x03: "R3",
        0x76: "ASTATX",
    }


def test_registers_agree_and_a_renamed_one_is_reported():
    # fewer than 100 registers in the synthetic file is itself reported; the others must agree
    bad = c.check_registers(CORE_XML, REGS)
    assert bad == ["only 4 universal registers found in the ArchDef"]
    bad = c.check_registers(CORE_XML, REGS.replace('"TCOUNT"', '"TCOUNTX"'))
    assert any("0x6f" in b and "TCOUNT" in b for b in bad)


def test_model_names_follow_the_register_groups():
    sys6, sys7, groups = c.rust_name_arrays(REGS)
    assert c.model_ureg_name(0x24, sys6, sys7, groups) == "M4"
    assert c.model_ureg_name(0x73, sys6, sys7, groups) == "MMASK"
    assert c.model_ureg_name(0x76, sys6, sys7, groups) == "ASTATX"


IOP_XML = """<regs>
<register name="SPICTL" type="REG_TYPE_IOP" read-address="0x1000" write-address="0x1000" />
<register name="SPIDMAC" type="REG_TYPE_IOP" read-address="0x1084" />
<register name="SPIEN" bit-position="0" type="REG_TYPE_IOP" parent="SPICTL" />
</regs>"""


def test_iop_registers_are_read_with_their_address_and_subregisters_skipped():
    assert c.parse_iop_registers(IOP_XML) == {"SPICTL": 0x1000, "SPIDMAC": 0x1084}


def test_iop_constants_are_compared_by_name_and_a_wrong_address_is_reported():
    src = {
        "a.rs": (
            "pub const SPIDMAC: u32 = 0x1084;\nconst OTHER: u32 = 0x5;\nconst SPICTL: u32 = 0x1001;"
        )
    }
    bad, compared = c.check_iop_constants(IOP_XML, src)
    assert compared == 2
    assert bad == ["a.rs: SPICTL = 0x1001, ArchDef 0x1000"]
