"""Unit tests for tools/oq36_pno_fx_transfer.py using synthetic in-memory fixtures."""

from __future__ import annotations

import struct
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import oq36_pno_fx_transfer as mod


def _synthetic_pno_fx_descs() -> tuple[list[mod.DmaDesc], list[mod.DmaDesc]]:
    pno_blob = struct.pack(
        "<14I",
        0x200040E4,
        0x28AC0000,
        0x04A64225,
        2,
        0xA0,
        40,
        0xFFFFFF64,
        0x200040C8,
        0x28B00000,
        0x04A64225,
        2,
        0xA0,
        40,
        0xFFFFFF64,
    )
    fx_blob = struct.pack(
        "<14I",
        0x20004154,
        0x28300830,
        0x04064223,
        2,
        0x800000,
        40,
        0xFF800004,
        0x20004138,
        0x282C0230,
        0x04064223,
        2,
        0x800000,
        40,
        0xFF800004,
    )
    return (
        mod.parse_l2_descriptors(pno_blob, 0x200040D8),
        mod.parse_l2_descriptors(fx_blob, 0x20004148),
    )


def test_parse_l2_descriptors_extracts_signed_2d_geometry() -> None:
    pno_2d, fx_2d = _synthetic_pno_fx_descs()
    assert len(pno_2d) == 2
    assert len(fx_2d) == 2
    assert pno_2d[0].signed_ymod() == -0x9C
    assert fx_2d[0].signed_ymod() == -0x800000 + 4


def test_pno_mp_alias_maps_to_fx_clock_word_in_both_halves_and_cores() -> None:
    pno_2d, fx_2d = _synthetic_pno_fx_descs()

    # Half 0: I5 -> DM(0xB0024), I6 -> DM(0xB004C) => FX c1/c2 DM(0xC0230)
    assert pno_2d[0].locate_byte(mod.mp_alias_to_byte(0x0A2B0024)) == (0, 36)
    assert pno_2d[0].locate_byte(mod.mp_alias_to_byte(0x0A2B004C)) == (1, 36)
    assert mod.byte_to_core_dm(fx_2d[0].element_addr(0, 36)) == (1, 0xC0230)
    assert mod.byte_to_core_dm(fx_2d[0].element_addr(1, 36)) == (2, 0xC0230)

    # Half 1: I5 -> DM(0xC0024), I6 -> DM(0xC004C) => FX c1/c2 DM(0xB00B0)
    assert pno_2d[1].locate_byte(mod.mp_alias_to_byte(0x0A2C0024)) == (0, 36)
    assert pno_2d[1].locate_byte(mod.mp_alias_to_byte(0x0A2C004C)) == (1, 36)
    assert mod.byte_to_core_dm(fx_2d[1].element_addr(0, 36)) == (1, 0xB00B0)
    assert mod.byte_to_core_dm(fx_2d[1].element_addr(1, 36)) == (2, 0xB00B0)


def test_trace_mp_alias_reports_fx_and_org_targets() -> None:
    pno_2d, fx_2d = _synthetic_pno_fx_descs()
    pno_lin = [(0x20004060, 0x28AC0320, 0x44225, 20)]
    org_lin = [(0x20004120, 0x282C0320, 0x44223, 20)]

    fx_lines = mod.trace_mp_alias(0x0A2B0024, pno_2d, fx_2d, pno_lin, org_lin)
    assert any("FX c1 DM(0xc0230)" in ln for ln in fx_lines)

    org_lines = mod.trace_mp_alias(0x0A2B00DA, pno_2d, fx_2d, pno_lin, org_lin)
    assert any("word=18" in ln for ln in org_lines)
    assert any("ORG c1 DM(0xb00da)" in ln for ln in org_lines)


def test_byte_to_core_dm_rejects_out_of_range() -> None:
    with pytest.raises(ValueError):
        mod.byte_to_core_dm(0x20004000)


def test_read_pno_ptrs_reads_six_words() -> None:
    buf = bytearray((mod.PNO_PTR_BASE + mod.PNO_PTR_COUNT) * 4)
    expected = [0x0A2B00C8, 0x0A2B00DA, 0x0A2B0018, 0x0A2B0024, 0x0A2B0040, 0x0A2B004C]
    for i, val in enumerate(expected):
        struct.pack_into("<I", buf, (mod.PNO_PTR_BASE + i) * 4, val)
    ptrs = mod.read_pno_ptrs(bytes(buf))
    assert [ptrs[mod.PNO_PTR_BASE + i] for i in range(6)] == expected


def _wrap_ldr_data_block(address: int, payload: bytes) -> bytes:
    """Wrap `payload` in a 16-byte `ns4_dsp_ldr` DATA block with a valid XOR checksum."""
    raw_hdr = struct.pack("<4I", mod.ns4_dsp_ldr.DATA, address, len(payload), 0)
    chk = mod.ns4_dsp_ldr.header_checksum(raw_hdr)
    hdr = struct.pack("<4I", mod.ns4_dsp_ldr.DATA | (chk << 24), address, len(payload), 0)
    return hdr + payload


def test_load_descriptors_skips_ldr_header_and_keeps_end_of_payload(tmp_path: Path) -> None:
    # Put a 2D descriptor at payload offset +0x00 and a linear descriptor at the very end so any
    # missing HEADER offset shifts addresses by 16 bytes AND drops the trailing descriptor.
    desc_2d = struct.pack("<7I", 0x2000401C, 0x28AC0000, 0x04A64225, 2, 0xA0, 40, 0xFFFFFF64)
    desc_lin = struct.pack("<4I", 0x2000402C, 0x28AC0320, 0x00044225, 20)
    ldr_path = tmp_path / "synth.bin"
    ldr_path.write_bytes(_wrap_ldr_data_block(0x20004000, desc_2d + desc_lin))

    found_2d = mod.load_l2_descriptors(ldr_path)
    assert len(found_2d) == 1
    assert found_2d[0].at == 0x20004000
    assert found_2d[0].addr == 0x28AC0000

    found_lin = mod.load_linear_descriptors(ldr_path)
    assert (0x2000401C, 0x28AC0320, 0x00044225, 20) in found_lin
