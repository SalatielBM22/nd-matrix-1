"""The fitted delay shaper law and its check, on synthetic images."""

import struct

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
