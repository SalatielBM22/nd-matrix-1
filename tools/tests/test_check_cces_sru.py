import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_sru as c  # noqa: E402

# Synthetic header: two clock inputs and one pin input, one PBEN pair (DAI_ and plain alias), one
# SRU2 input. Names and numbers are invented for the test, not copied from the vendor file.
HEADER = """
#define MASK_A   0x1f
#define MASK_B   0x3f
#define MASK_A2  0x1f
#define FOO_CLK_I_GROUP  GROUP_A
#define BAR_CLK_I_GROUP  GROUP_A
#define FOO_CLK_I_REG    SRU_CLK0
#define BAR_CLK_I_REG    SRU_CLK0
#define FOO_CLK_I_SHIFT  0
#define BAR_CLK_I_SHIFT  5
#define DAI_PBEN01_I_GROUP GROUP_B
#define DAI_PBEN01_I_REG   SRU_PBEN0
#define DAI_PBEN01_I_SHIFT 0
#define PBEN01_I_GROUP GROUP_B
#define PBEN01_I_REG   SRU_PBEN0
#define PBEN01_I_SHIFT 0
#define FLAG0_I_GROUP GROUP_A2
#define FLAG0_I_REG   SRU2_INPUT0
#define FLAG0_I_SHIFT 2
#define A_DAI_PB01_O  0x00
#define A_DAI_PB02_O  0x01
#define A_DAI_PB03_O  0x02
#define B_LOW         0x00
#define B_HIGH        0x01
#define B_GONE        0xFFFFFFFF
#define A2_LOW        0x00
#define A2_DPI_PB01_O 0x02
"""
DEFS = """
#define SRU_CLK0   (0x2430)  /* clock */
#define SRU_PBEN0  (0x2478)
#define SRU2_INPUT0 (0x1C00)
#define PCG_CTLA0  (0x24C0)  /* pcg */
#define PCG_ALIAS  (0x24C0)
"""
XML = """<sru-xml>
<peripheral name="P">
<signal name="FOO_CLK_I"/><signal name="INV_X_I"/><signal name="ONLY_XML_I"/>
</peripheral>
<group name="A"><source name="s">
<signal name="DAI_PB01_O" code="0x00"/><signal name="DAI_PB02_O" code="0x01"/>
<signal name="DAI_PB03_O" code="0x02"/>
</source></group>
<group name="B"><source name="s">
<signal name="DAI_LOW" code="0x00"/><signal name="DAI_HIGH" code="0x01"/>
</source></group>
<group name="C"/><group name="D"/><group name="E"/><group name="F"/>
<group name="A"><source name="s">
<signal name="DPI_LOW" code="0x00"/><signal name="DPI_PB01_O" code="0x02"/>
</source></group>
<group name="B"/><group name="C"/>
</sru-xml>"""


def hdr():
    return c.parse_header(HEADER)


def test_parse_header_reads_inputs_masks_and_codes():
    h = hdr()
    assert h["inputs"]["BAR_CLK"] == {"group": "A", "reg": "SRU_CLK0", "shift": 5}
    assert h["inputs"]["FLAG0"]["group"] == "A2"
    assert h["masks"]["A"] == 0x1F and h["masks"]["B"] == 0x3F
    assert h["codes"]["A"] == {"DAI_PB01_O": 0, "DAI_PB02_O": 1, "DAI_PB03_O": 2}
    assert "GONE" not in h["codes"]["B"]  # 0xFFFFFFFF is "no such route"
    assert h["codes"]["A2"]["DPI_PB01_O"] == 2


def test_parse_registers_and_names():
    regs = c.parse_registers(DEFS)
    assert regs == {"SRU_CLK0": 0x2430, "SRU_PBEN0": 0x2478, "SRU2_INPUT0": 0x1C00}
    names = c.parse_names(DEFS)
    assert names[0x24C0] == "PCG_CTLA0"  # first name of an address wins


def test_decode_register_names_nonzero_fields_only():
    h, regs = hdr(), c.parse_registers(DEFS)
    # BAR_CLK (shift 5) selects code 2 = PB03; FOO_CLK stays at the reset code 0 and is omitted.
    rows = c.decode_register(h, regs, 0x2430, 2 << 5)
    assert rows == [("BAR_CLK", "SRU_CLK0", 2, "DAI_PB03_O")]
    assert c.decode_register(h, regs, 0x2430, 0) == []


def test_decode_register_drops_the_pben_alias():
    h, regs = hdr(), c.parse_registers(DEFS)
    rows = c.decode_register(h, regs, 0x2478, 1)
    assert [r[0] for r in rows] == ["DAI_PBEN01"]
    assert rows[0][3] == "HIGH"


def test_decode_register_uses_the_sru2_group_and_shift():
    h, regs = hdr(), c.parse_registers(DEFS)
    rows = c.decode_register(h, regs, 0x1C00, 2 << 2)
    assert rows == [("FLAG0", "SRU2_INPUT0", 2, "DPI_PB01_O")]


def test_unknown_code_is_printed_as_a_number():
    h = hdr()
    assert c.source_name(h, "A", 0x1F) == "?0x1f"


def test_cross_check_accepts_equal_tables_and_prefix_spellings():
    bad, info = c.cross_check(hdr(), c.parse_xml(XML))
    # DAI_LOW / DPI_LOW (xml) against LOW (header) are the same signal; no conflict.
    assert bad == []
    assert not [i for i in info if "LOW" in i]


def test_cross_check_reports_a_code_conflict():
    x = c.parse_xml(XML.replace('name="DAI_PB03_O" code="0x02"', 'name="DAI_PB03_O" code="0x07"'))
    bad, _ = c.cross_check(hdr(), x)
    assert bad == ["group A: DAI_PB03_O header 2 xml 7"]


def test_cross_check_lists_one_sided_signals_as_information():
    x = c.parse_xml(XML.replace('<signal name="DAI_PB02_O" code="0x01"/>', ""))
    bad, info = c.cross_check(hdr(), x)
    assert bad == [] and info == ["group A: DAI_PB02_O only in header"]


def test_cross_check_needs_nine_groups():
    bad, _ = c.cross_check(hdr(), c.parse_xml("<sru-xml><group name='A'/></sru-xml>"))
    assert bad and "groups" in bad[0]


def test_norm_aliases():
    assert c.norm("DAI_LOW") == "LOW" and c.norm("DPI_HIGH") == "HIGH"
    assert c.norm("MISCB3_O") == "MISC3_O"
    assert c.norm("DIT_BLK_START_O") == "BLK_START_O"
    assert c.norm("DAI_PB01_O") == "DAI_PB01_O"


def test_names_check_flags_xml_inputs_the_header_lacks():
    out = c.names_check(hdr(), c.parse_xml(XML))
    assert out == ["input ONLY_XML: xml only"]  # FOO_CLK is routed, INV_ inputs are skipped


LOG = """# IMG1
write DM(0x2430) = 0x2 at pc 0x1c0f89, step 8644
write DM(0x2430) = 0x42 at pc 0x1c0f95, step 8650
noise line
write DM(0x24c0) = 0x5 at pc 0x1, step 3
# IMG2
write DM(0x2478) = 0x1 at pc 0x1, step 1
"""


def test_parse_log_groups_writes_per_image_in_order():
    logs = c.parse_log(LOG)
    assert logs["IMG1"][0x2430] == [0x2, 0x42]
    assert logs["IMG2"] == {0x2478: [1]}


def test_report_decodes_final_values_and_lists_unwritten_registers():
    h, regs = hdr(), c.parse_registers(DEFS)
    text = c.report(h, regs, c.parse_log(LOG), c.parse_names(DEFS))
    assert "SRU_CLK0 0x2430: 2 writes, final 0x00000042" in text
    # 0x42: FOO_CLK field (bits 0..4) = 2, BAR_CLK field (bits 5..9) = 2
    assert "    FOO_CLK_I <- DAI_PB03_O (0x02)" in text
    assert "    BAR_CLK_I <- DAI_PB03_O (0x02)" in text
    assert "never written: SRU2_INPUT0, SRU_PBEN0" in text.split("## IMG2")[0]
    assert "PCG_CTLA0 0x24c0: 1 writes, final 0x00000005" in text


def test_report_keeps_a_register_that_was_never_written_apart_from_a_written_zero():
    h, regs = hdr(), c.parse_registers(DEFS)
    logs = c.parse_log("# I\nwrite DM(0x2478) = 0x0 at pc 0x1, step 1\n")
    text = c.report(h, regs, logs, {})
    assert "SRU_PBEN0 0x2478: 1 writes, final 0x00000000" in text
    assert "never written: SRU2_INPUT0, SRU_CLK0" in text


def test_main_is_a_no_op_without_cces(tmp_path: Path, monkeypatch, capsys):
    monkeypatch.setattr(sys, "argv", ["check_cces_sru.py", "--cces", str(tmp_path)])
    assert c.main() == 0
    assert "not installed" in capsys.readouterr().err
