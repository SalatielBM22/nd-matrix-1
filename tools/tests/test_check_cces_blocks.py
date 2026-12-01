import copy
import os
import sys
from pathlib import Path

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_blocks as c  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def good():
    """A consistent (header, irq, ldf, model) set built by hand from the values the model uses."""
    hdr = {
        "ADI_TRU0_BASE": 0x3108A000,
        "REG_TRU0_SSR0": 0x3108A000,
        "REG_TRU0_SSR123": 0x3108A000 + 4 * 123,
        "REG_TRU0_MTR": 0x3108A7E0,
        "ADI_LP1_BASE": 0x30FFE100,
        "ADI_CGU0_BASE": 0x3108D000,
        "REG_CGU0_CTL": 0x3108D000,
        "REG_CGU0_STAT": 0x3108D008,
        "REG_RCU0_MSG": 0x3108C06C,
        "REG_RCU0_CRSTAT": 0x3108C00C,
        "BITP_CGU_CTL_MSEL": 8,
        "BITM_CGU_CTL_MSEL": 0x7F00,
        "BITP_CGU_CTL_DF": 0,
        "BITM_CGU_CTL_DF": 1,
        "BITP_CGU_STAT_PLLEN": 0,
        "BITP_CGU_STAT_PLOCK": 2,
        "BITP_RCU_MSG_C2IDLE": 10,
        "BITP_RCU_CRSTAT_CR2": 2,
        "BITP_RCU_CRCTL_CR2": 2,
        "BITM_CGU_DIV_UPDT": 1 << 30,
        "BITM_CGU_DIV_ALGN": 1 << 29,
        "BITM_CGU_DIV_LOCK": 1 << 31,
    }
    for name, (shift, mask) in {
        "CSEL": (0, 0x1F),
        "S0SEL": (5, 0xE0),
        "SYSSEL": (8, 0x1F00),
        "S1SEL": (13, 0xE000),
        "DSEL": (16, 0x1F0000),
        "OSEL": (22, 0x1FC00000),
    }.items():
        hdr[f"BITP_CGU_DIV_{name}"] = shift
        hdr[f"BITM_CGU_DIV_{name}"] = mask
    irq = {}
    sec = [60, 62, 64, 66, 90, 92, 94, 96]
    for n, (p, h) in enumerate(c.SPORT_CHANNELS):
        tag = f"SPORT{p}_{h}_DMA"
        hdr[f"ADI_DMA{n}_BASE"] = 0x31022000 + 0x80 * n
        hdr[f"TRGM_{tag}"] = 20 + n
        hdr[f"TRGS_{tag}"] = 16 + n
        irq[f"{tag}_IRQn"] = sec[n]
    for b, m, s, i, vals in (
        (
            "ADI_DMA26_BASE",
            "TRGM_SPI2_TXDMA",
            "TRGS_SPI2_TXDMA",
            "SPI2_TXDMA_IRQn",
            (0x31046200, 32, 28, 68),
        ),
        (
            "ADI_DMA27_BASE",
            "TRGM_SPI2_RXDMA",
            "TRGS_SPI2_RXDMA",
            "SPI2_RXDMA_IRQn",
            (0x31046280, 33, 29, 69),
        ),
        (
            "ADI_DMA36_BASE",
            "TRGM_LP1_DMA",
            "TRGS_LP1_DMA",
            "LP1_DMA_IRQn",
            (0x30FFF080, 40, 33, 79),
        ),
    ):
        hdr[b], hdr[m], hdr[s], irq[i] = vals
    model = {
        "tru_base": 0x3108A000,
        "lp1_base": 0x30FFE100,
        "sport_sec": sec,
        "sport_base": 0x31022000,
        "sport_stride": 0x80,
        "sport_master0": 20,
        "sport_slave0": 16,
        "extra": [
            (0x31046200, "Spi2Tx", 32, 28, 68),
            (0x31046280, "Spi2Rx", 33, 29, 69),
            (0x30FFF080, "Lp1", 40, 33, 79),
        ],
        "tru_words": 256,
        "tru_window": 0x400,
        "l2_base": 0x20000000,
        "l2_bytes": 0x100000,
        "devs": {0x3108D008: {5}, 0x3108C06C: {0x400}, 0x3108C00C: {4}},
        "msel": 20,
    }
    segs = [(0x20000000, 0x20003FFF), (0x20004000, 0x200FFFFF)]
    return hdr, irq, segs, model


def failures(rows):
    return [line for ok, line in rows if not ok]


def test_consistent_inputs_pass_every_check():
    rows = c.check(*good())
    assert len(rows) > 60
    assert failures(rows) == []


@pytest.mark.parametrize(
    "mutate, needle",
    [
        (lambda h, i, s, m: m.update(tru_base=0x3108B000), "TRU0 base"),
        (lambda h, i, s, m: m.update(msel=18), "MSEL"),
        (lambda h, i, s, m: m["sport_sec"].__setitem__(3, 67), "SPORT1_B_DMA SEC id"),
        (lambda h, i, s, m: m.update(l2_bytes=0x80000), "L2 size"),
        (lambda h, i, s, m: m["devs"].update({0x3108D008: {7}}), "CGU0_STAT preset"),
        (lambda h, i, s, m: m["devs"].pop(0x3108C06C), "RCU0_MSG preset"),
        (lambda h, i, s, m: h.update(BITP_CGU_DIV_SYSSEL=9), "CGU0_DIV.SYSSEL"),
        (lambda h, i, s, m: h.update(TRGS_LP1_DMA=34), "Lp1 TRU slave"),
        (lambda h, i, s, m: s.__setitem__(1, (0x20004100, 0x200FFFFF)), "L2"),
    ],
)
def test_a_wrong_constant_is_reported(mutate, needle):
    hdr, irq, segs, model = (copy.deepcopy(x) for x in good())
    mutate(hdr, irq, segs, model)
    bad = failures(c.check(hdr, irq, segs, model))
    assert any(needle in line for line in bad), bad


def test_parse_defines_reads_plain_numbers_and_masks():
    text = (
        "#define REG_FOO_CTL 0x3108D000 /* x */\n"
        "#define BITP_FOO_A    8 /* y */\n"
        "#define BITM_FOO_A (_ADI_MSK_3(0x00007F00,0x00007F00UL, uint32_t )) /* z */\n"
    )
    d = c.parse_defines(text)
    assert d == {"REG_FOO_CTL": 0x3108D000, "BITP_FOO_A": 8, "BITM_FOO_A": 0x7F00}


def test_parse_irqs_and_ldf_segments():
    assert c.parse_irqs("  FOO_A_DMA_IRQn = (ADI_INTR_BASE + 60), /*!< x */") == {
        "FOO_A_DMA_IRQn": 60
    }
    ldf = (
        "mem_L2B1P1_bw { TYPE(BW RAM) START(0x20000000) END(0x20003fff) WIDTH(8) }\n"
        "mem_L1 { START(0x1) END(0x2) }"
    )
    assert c.parse_ldf_l2(ldf) == [(0x20000000, 0x20003FFF)]


def test_parse_model_reads_the_real_sources():
    files = {k: (ROOT / v).read_text(encoding="utf-8") for k, v in c.FILES.items()}
    m = c.parse_model(files)
    assert m["tru_base"] == 0x3108A000
    assert m["sport_sec"][0] == 60 and len(m["sport_sec"]) == 8
    assert [e[1] for e in m["extra"]] == ["Spi2Tx", "Spi2Rx", "Lp1"]
    assert m["l2_bytes"] == 0x100000
    assert m["msel"] == 20
    assert m["devs"][0x3108D008] == {5}


def test_main_is_a_no_op_without_cces(tmp_path: Path, monkeypatch, capsys):
    monkeypatch.setattr(sys, "argv", ["check_cces_blocks.py", "--cces", str(tmp_path)])
    assert c.main() == 0
    assert "not installed" in capsys.readouterr().err


@pytest.mark.skipif(not (Path(c.DEFAULT_CCES) / c.REG_H).exists(), reason="CCES is not installed")
def test_the_model_matches_the_installed_headers():
    assert failures(c.check(*c.load(Path(c.DEFAULT_CCES), ROOT))) == []
