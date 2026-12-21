import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import sample_style_decode as s  # noqa: E402


def sty(**put) -> bytes:
    b = bytearray(92)
    for pos, val in put.items():
        b[int(pos[1:])] = val
    return bytes(b)


def test_short_payloads_are_rejected():
    assert s.decode_style(bytes(81)) is None
    assert s.decode_style(bytes(82)) is not None


def test_bytes_map_to_the_preset_fields():
    d = s.decode_style(sty(b3=2, b7=65, b79=40))
    assert d == {"amp_velocity": 2, "release_knob": 40, "vibrato_raw": 64}
    assert abs(s.vibrato_hz(64) - 5.0236) < 1e-3


def test_vibrato_byte_zero_is_the_5_5_hz_default():
    d = s.decode_style(sty())
    assert d["vibrato_raw"] == 74
    assert abs(s.vibrato_hz(74) - 5.496) < 1e-3


def test_the_extended_record_uses_its_own_release_byte():
    b = bytearray(108)
    b[79], b[98] = 49, 53
    assert s.decode_style(bytes(b))["release_knob"] == 49
    b[95] = 1
    assert s.decode_style(bytes(b))["release_knob"] == 53


def test_parse_chunks_walks_the_tagged_chunks():
    body = b"\x00" * 0x3C
    for tag, payload in ((b"\x00hdr", b"ab"), (b"\x00sty", b"xyz")):
        body += tag + struct.pack(">II", 1, len(payload)) + payload
    assert s.parse_chunks(body) == [(b"\x00hdr", b"ab"), (b"\x00sty", b"xyz")]
    assert (
        s.parse_chunks(body + b"\x00sty" + struct.pack(">II", 1, 99) + b"zz")[-1][0] == b"\x00sty"
    )
    assert len(s.parse_chunks(body + b"\x00sty" + struct.pack(">II", 1, 99) + b"zz")) == 2


def test_score_counts_matches_per_rule():
    styles = {"a.nsmp4": s.decode_style(sty(b3=2, b7=65, b79=40))}
    good = {
        "entry": "a.nsmp4",
        "amp_velocity": 2,
        "vib_rate_hz": s.vibrato_hz(64),
        "amp_knobs": [0, 127, 40],
    }
    edited = dict(good, amp_velocity=1, amp_knobs=[30, 100, 41])
    other = dict(good, entry="b.nsmp4")
    got = s.score([good, edited, other], styles)
    assert got["amp_velocity"] == (1, 2)
    assert got["release"] == (1, 2)
    assert got["vibrato"] == (2, 2)
    assert got["decay_hold"] == (1, 2)
    assert got["attack0"] == (1, 2)
