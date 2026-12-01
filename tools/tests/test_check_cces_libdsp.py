import os
import struct
import sys
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import check_cces_libdsp as c  # noqa: E402


def elf(code: bytes) -> bytes:
    """A 32-bit ELF with one executable section holding `code` (and a null section 0)."""
    head = bytearray(52)
    head[:4] = b"\x7fELF"
    struct.pack_into("<I", head, 0x20, 52 + len(code))
    struct.pack_into("<H", head, 0x30, 2)
    hdrs = struct.pack("<10I", *([0] * 10)) + struct.pack(
        "<10I", 0, 1, 4, 0, 52, len(code), 0, 0, 1, 0
    )
    return bytes(head) + code + hdrs


def test_to_image_order_swaps_parcel_bytes_and_reverses_isa_words():
    x = bytes(range(1, 13))
    assert c.to_image_order(x).hex() == "02010403060508070a090c0b"
    assert c.to_image_order(x, isa=True).hex() == "0605040302010c0b0a090807"
    assert c.to_image_order(b"\x01\x02\x03") == b"\x02\x01"  # an odd tail byte is dropped


def test_longest_run():
    assert c.longest_run([]) == 0
    assert c.longest_run([True, True, False, True, True, True, False]) == 3


def test_image_windows_skip_zero_pages_and_flat_windows():
    data = bytes(c.PAGE) + bytes(range(1, 40)) + bytes(c.PAGE)
    w = c.image_windows(data)
    assert bytes(range(1, 9)) in w and bytes(range(3, 11)) in w
    assert b"\x00" * 8 not in w
    assert all(len(set(x)) >= 3 for x in w)


def test_object_stats_counts_hits_runs_and_controls():
    parcels = struct.pack(">8H", 0x0102, 0x0304, 0x0506, 0x0708, 0x090A, 0x0B0C, 0x0D0E, 0x0F10)
    hay = {bytes([2, 1, 4, 3, 6, 5, 8, 7]), bytes([4, 3, 6, 5, 8, 7, 10, 9])}  # image order
    s = c.object_stats(elf(parcels), hay)
    assert s["windows"] == 5 and s["hits"] == 2 and s["run"] == 2
    assert s["control"] == 0 and s["wrong_order"] == 0
    # the same windows in the object's own byte order are the "wrong order" control
    wrong = {parcels[0:8]}
    assert c.object_stats(elf(parcels), wrong)["wrong_order"] == 1


def test_search_reports_a_control_object(tmp_path: Path, capsys):
    code = struct.pack(">6H", 0x0102, 0x0304, 0x0506, 0x0708, 0x090A, 0x0B0C)
    (tmp_path / "obj").mkdir()
    (tmp_path / "obj" / "ctl.doj").write_bytes(elf(code))
    (tmp_path / "other.doj").write_bytes(b"")  # not in objdir: ignored
    image = tmp_path / "img.bin"
    image.write_bytes(bytes(c.PAGE) + c.to_image_order(code) + bytes(c.PAGE))
    assert c.search(tmp_path / "obj", [image], "ctl.doj") == 0
    out = capsys.readouterr().out
    assert "1 objects" in out and "longest run of consecutive hits in any object" in out
    image.write_bytes(bytes(c.PAGE))
    assert c.search(tmp_path / "obj", [image], "ctl.doj") == 1


def test_main_is_a_no_op_without_cces(tmp_path: Path, monkeypatch, capsys):
    monkeypatch.setattr(
        sys,
        "argv",
        ["check_cces_libdsp.py", "build", "libdsp", "489", "Os", "o", "--cces", str(tmp_path)],
    )
    assert c.main() == 0
    assert "not installed" in capsys.readouterr().err
