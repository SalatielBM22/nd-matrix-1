"""Unit tests for tools/check_npno_strokes.py."""

from __future__ import annotations

import struct
import zipfile
from pathlib import Path

import check_npno_strokes as mod


def _make_fake_npno(channels: int, pages: list[int], extra_bytes: int = 256) -> bytes:
    header = bytearray(mod.STROKE_TABLE)
    struct.pack_into(">H", header, mod.CHANNELS_AT, channels)
    struct.pack_into(">H", header, mod.NSTROKES_AT, len(pages))
    unit = mod.PAGE_BYTES * channels
    table = bytearray(len(pages) * mod.STROKE_SIZE)
    max_off = 0
    for idx, page in enumerate(pages):
        file_off = mod.GRID_ORIGIN + page * unit
        raw_off = file_off - mod.CNSP_BASE
        struct.pack_into(">I", table, idx * mod.STROKE_SIZE + 8, raw_off)
        max_off = max(max_off, file_off)
    pad_len = max(0, max_off + extra_bytes - (len(header) + len(table)))
    return bytes(header) + bytes(table) + bytes(pad_len)


def test_check_bank_accepts_valid_synthetic_npno(tmp_path: Path) -> None:
    bank = tmp_path / "bank.ns4b"
    with zipfile.ZipFile(bank, "w") as zf:
        zf.writestr("Piano/Test/Mono.npno", _make_fake_npno(1, [4, 8, 12]))
        zf.writestr("Piano/Test/Stereo.npno", _make_fake_npno(2, [2, 5]))
    rep = mod.check_bank(bank)
    assert rep.ok()
    assert rep.files == 2
    assert rep.max_strokes == 3
    assert rep.total_strokes == 5
    assert rep.grid_aligned == 5
    assert rep.oob == 0
    assert rep.non_monotonic == 0
    assert rep.bad_ch == 0


def test_check_bank_detects_oob_and_unaligned(tmp_path: Path) -> None:
    bank = tmp_path / "bad.ns4b"
    data = bytearray(_make_fake_npno(1, [4, 8], extra_bytes=16))
    # Corrupt second stroke offset to be unaligned and beyond EOF.
    struct.pack_into(">I", data, mod.STROKE_TABLE + mod.STROKE_SIZE + 8, 0xFFFF_0000)
    with zipfile.ZipFile(bank, "w") as zf:
        zf.writestr("Bad.npno", bytes(data))
    rep = mod.check_bank(bank)
    assert not rep.ok()
    assert rep.oob == 1
    assert rep.grid_aligned == 1


def test_check_bank_rejects_zip_without_npno(tmp_path: Path) -> None:
    bank = tmp_path / "empty.ns4b"
    with zipfile.ZipFile(bank, "w") as zf:
        zf.writestr("README.txt", "no piano samples here")
    rep = mod.check_bank(bank)
    assert not rep.ok()
    assert rep.files == 0
    assert rep.total_strokes == 0


def test_main_skips_when_bank_absent(tmp_path: Path, capsys) -> None:
    rc = mod.main([str(tmp_path / "missing.ns4b")])
    assert rc == 0
    assert "SKIPPED" in capsys.readouterr().out
