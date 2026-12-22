"""The fitted delay shaper law and its check, on synthetic images."""

import re
import struct
from pathlib import Path

import fx_delay_analog as da
import pytest


def image(offset: float) -> bytes:
    first, count = da.TABLE_CENTRE - da.TABLE_HALF, 2 * da.TABLE_HALF + 1
    entries = [da.law((i - da.TABLE_HALF) / da.TABLE_HALF) + offset for i in range(count)]
    return bytes(4 * first) + struct.pack(f"<{count}f", *entries)


def test_the_law_is_a_soft_asymmetric_saturation() -> None:
    assert da.law(0.0) == 0.0
    assert da.law(-1.0) == pytest.approx(-1.0, abs=1e-5)
    assert da.law(1.0) == pytest.approx(0.67667, abs=1e-5)
    assert (da.law(1e-3) - da.law(0.0)) / 1e-3 == pytest.approx(0.92, abs=1e-3)


def test_check_passes_on_the_law_and_fails_off_it(tmp_path, capsys) -> None:
    good, bad = tmp_path / "good.bin", tmp_path / "bad.bin"
    good.write_bytes(image(0.0))
    bad.write_bytes(image(1e-4))
    assert da.main(["check", str(good)]) == 0
    assert da.main(["check", str(bad)]) == 1
    assert "1025 entries" in capsys.readouterr().out


def test_a_short_image_is_refused() -> None:
    with pytest.raises(ValueError):
        da.table(bytes(16))


def test_word_float_reads_ieee_words() -> None:
    assert da.word_float(0x3F800000) == 1.0


@pytest.mark.parametrize("entry", [float("nan"), float("inf")])
def test_a_non_finite_table_entry_is_refused(entry) -> None:
    bad = bytearray(image(0.0))
    struct.pack_into("<f", bad, 4 * da.TABLE_CENTRE, entry)
    with pytest.raises(ValueError, match="non-finite"):
        da.table(bytes(bad))


def test_the_rust_port_ships_the_same_law() -> None:
    source = Path(__file__).parents[2] / "crates/nord-core/src/fx/fw_delay_analog.rs"
    found = re.search(r"const LAW: \[f32; 8\] = \[(.*?)\];", source.read_text(), re.S)
    assert found is not None
    rust = [float(v.replace("_", "")) for v in found[1].split(",") if v.strip()]
    assert rust == list(da.COEFFICIENTS)


def test_the_words_a_unit_must_write() -> None:
    every = dict.fromkeys((-1, 0, 1, 5), 0)
    assert da.missing_words(0, every) == []
    assert da.missing_words(4, {}) == [-1, 0, 1, 5]
    # only the organ unit writes its time pole
    assert da.missing_words(da.ORGAN_UNIT, every) == [da.TIME_OFFSET]
