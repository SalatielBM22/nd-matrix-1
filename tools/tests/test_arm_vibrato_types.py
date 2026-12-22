import arm_vibrato_types as avt
import ns4_inspect
import pytest

PROGRAM = bytes(48 + 820)


def organ(data: bytes) -> dict:
    return ns4_inspect.decode_organ_payload(data[93:228])


def test_patched_fields_are_the_ones_the_inspector_reads():
    got = organ(avt.patch_types(PROGRAM, (4, 1, 3)))["vibrato"]
    assert (got["type"], got["vox_type"], got["farfisa_type"]) == ("V3", "V2", 3)


def test_patch_touches_only_the_seven_type_bits():
    out = avt.patch_types(bytes([0xFF]) * len(PROGRAM), (0, 0, 0))
    cleared = sum(8 - bin(b).count("1") for b in out)
    assert cleared == 7
    assert len(out) == len(PROGRAM)


def test_value_that_does_not_fit_is_refused():
    with pytest.raises(ValueError, match="does not fit"):
        avt.patch_types(PROGRAM, (0, 4, 0))
