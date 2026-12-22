import sty_parse_map as sm


def test_changed_fields_reports_object_offsets_of_changed_words():
    base = bytes(16)
    probe = bytes(4) + b"\x55\0\0\0" + bytes(8)
    assert sm.changed_fields(base, probe) == [(sm.OBJECT_OFFSET + 4, b"\x55\0\0\0")]
    assert sm.changed_fields(base, base) == []


def test_payload_sets_only_the_probed_byte():
    assert sm.payload(4, None) == bytes(4)
    assert sm.payload(4, 2) == bytes([0, 0, sm.PROBE_VALUE, 0])
