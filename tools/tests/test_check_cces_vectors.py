import os
import sys
from pathlib import Path

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_vectors as c  # noqa: E402

TABLE = """
___int_EMUI:
INT_JUMP(RSTI,___lib_start)          // 0x04 - Reset
INT(IICDI)                           // 0x08
INT_IRQ(TMZHI)                       // 0x0c
RESERVED_INTERRUPT                   // 0x10
#if defined(X)
INT_JUMP(CB7I,stub)
#else
INT(CB7I)
#endif
"""
HEADER = """
/* IRPTL register */
#define EMUI (BIT_0)
#define RSTI (BIT_1)
#define IICDI (BIT_2)
#define TMZHI (BIT_3)
/* LIRPTL register */
#define CB7I (BIT_0)
"""
VECTORS = 'const NAMES: [&str; VECTOR_COUNT] = ["EMUI", "RSTI", "IICDI", "TMZHI", "RSV7", "CB7I"];'
INTERRUPTS = "const PUSHES_STATUS: [u8; 1] = [3];"


def test_vector_table_numbers_entries_and_counts_the_if_pair_once():
    got = c.parse_vector_table(TABLE)
    assert [(n, name) for n, name, _ in got] == [
        (0, "EMUI"),
        (1, "RSTI"),
        (2, "IICDI"),
        (3, "TMZHI"),
        (4, "RSV"),
        (5, "CB7I"),
    ]
    assert [name for _, name, irq in got if irq] == ["TMZHI"]


def test_a_comment_offset_that_disagrees_with_the_entry_number_is_an_error():
    with pytest.raises(ValueError):
        c.parse_vector_table("___int_EMUI:\nINT(IICDI)  // 0x14\n")


def test_header_bits_keep_the_register_they_were_declared_under():
    assert c.parse_header_bits(HEADER)["TMZHI"] == ("IRPTL", 3)
    assert c.parse_header_bits(HEADER)["CB7I"] == ("LIRPTL", 0)


def test_the_synthetic_sources_agree_except_where_the_model_slot_differs():
    # the real model puts vector 5 in IRPTL, so CB7I (LIRPTL 0 here) is the one difference
    assert c.check(TABLE, HEADER, VECTORS, INTERRUPTS) == [
        "CB7I: header ('LIRPTL', 0), model ('IRPTL', 5)"
    ]


def test_a_renamed_vector_and_a_wrong_push_set_are_reported():
    bad = c.check(
        TABLE, HEADER, VECTORS.replace('"RSTI"', '"XXXX"'), INTERRUPTS.replace("[3]", "[2]")
    )
    assert any("vector 1" in b for b in bad)
    assert any("status-stack" in b for b in bad)


def test_rust_helpers_read_the_model_constants():
    assert c.rust_names(VECTORS)[:2] == ["EMUI", "RSTI"]
    assert c.rust_pushes(INTERRUPTS) == [3]
    assert c.rust_slot(25) == ("IRPTL", 17) and c.rust_slot(28) == ("LIRPTL", 8)


@pytest.mark.skipif(
    not (Path(c.DEFAULT_CCES) / c.VECTOR_TABLE).exists() and "NS4_CCES" not in os.environ,
    reason="CCES not installed",
)
def test_the_real_model_agrees_with_the_cces_sources():
    assert c.main([]) == 0


TABLE_215 = """
RESERVED_INTERRUPT          // 0x08  reserved
INT_JUMP(PARI,_x)           // 0x0c  L1 parity error
INT(SOVFI)                  // 0x1c  overflow
INT_SEC(SECI)               // 0x3c  SEC
INT(FIRI)                   // 0x34  other part
"""
IDS_215 = """
#elif defined(__ADSP215xx__)
#define ADI_CID_PARI    0x03000000
#define ADI_CID_SOVFI   0x07000004
#define ADI_CID_SECI    0x0F000008
#else
"""
NAMES_215 = (
    'const NAMES_215: [&str; VECTOR_COUNT_215] = ["", "", "", "PARI", "", "", "", "SOVFI",'
    ' "", "", "", "", "", "", "", "SECI"];'
)


def test_the_2157x_table_ids_and_model_names_agree():
    assert c.parse_215_table(TABLE_215)[7] == "SOVFI"
    assert c.parse_215_ids(IDS_215) == {"PARI": 3, "SOVFI": 7, "SECI": 15}
    assert c.check_215(TABLE_215, IDS_215, NAMES_215) == []


def test_a_2157x_model_name_in_the_wrong_slot_is_reported():
    bad = c.check_215(TABLE_215, IDS_215, NAMES_215.replace('"SOVFI"', '"XXXX"'))
    assert any("SOVFI" in b for b in bad)
