"""Unit tests for tools/make_program_eeprom.py (no firmware)."""

from __future__ import annotations

import arm_store as st
import make_program_eeprom as mpe
from test_arm_program_load import blank_image, program


def stored_name(image: bytes) -> str:
    first = st.split_image(image)[0]
    return st.unpack_record(st.unpack_clusters(first))["name"]


def test_make_image_stores_the_program_under_its_name() -> None:
    image = mpe.make_image(blank_image(), program(0b010, 0, 0b10), "Acoustic Guitar")
    assert stored_name(image) == "Acoustic Guitar"
    assert len(image) == len(blank_image())
    assert image != blank_image()


def test_a_long_name_is_cut_to_the_record_field() -> None:
    long = "x" * 40
    image = mpe.make_image(blank_image(), program(), long)
    assert stored_name(image) == "x" * mpe.NAME_MAX


def test_the_cli_writes_the_image_and_reports_it(tmp_path, capsys) -> None:
    (tmp_path / "base.bin").write_bytes(blank_image())
    (tmp_path / "Piano B.ns4p").write_bytes(program(0b010, 0, 0b10))
    out = tmp_path / "sub" / "eeprom-sample.bin"
    code = mpe.main([str(tmp_path / "base.bin"), str(tmp_path / "Piano B.ns4p"), str(out)])
    assert code == 0
    assert stored_name(out.read_bytes()) == "Piano B"
    assert "Piano B" in capsys.readouterr().out
