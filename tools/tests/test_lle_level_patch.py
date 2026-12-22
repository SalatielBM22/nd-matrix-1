import struct
import zlib

import lle_level_patch as p
import ns4_inspect


def program() -> bytes:
    """A synthetic `.ns4p`: 48-byte header and an 820-byte zero payload."""
    return p.seal(bytes(48 + 820))


def decoded(data: bytes) -> dict:
    return ns4_inspect.decode_cbin_payload("ns4p", data[48:])


def test_levels_land_where_the_inspector_reads_them():
    d = decoded(p.with_levels(program(), {"organ_b": 5, "piano_a": 127, "piano_b": 64}))
    assert round(d["organ"]["layer_b"]["level"] * 127) == 5
    assert d["organ"]["layer_a"]["level"] == 0
    assert d["piano"]["layer_a"]["level"] == 1.0
    assert round(d["piano"]["layer_b"]["level"] * 127) == 64


def test_synth_levels_and_level_of():
    data = p.with_levels(program(), {"synth_a": 90, "synth_c": 3})
    assert p.level_of(data, "synth_a") == 90 and p.level_of(data, "synth_c") == 3
    d = decoded(data)["synth"]
    assert round(d["layer_a"]["level"] * 127) == 90
    assert d["layer_b"]["level"] == 0


def test_isolate_mutes_every_other_layer():
    full = p.with_levels(program(), dict.fromkeys(p.LEVEL_BIT, 100))
    data = p.isolate(full, "piano_a", 40)
    assert p.level_of(data, "piano_a") == 40
    assert all(p.level_of(data, n) == 0 for n in p.LEVEL_BIT if n != "piano_a")


def test_the_header_crc_follows_the_edit():
    data = p.with_levels(program(), {"piano_a": 1})
    assert struct.unpack_from("<I", data, 24)[0] == zlib.crc32(data[44:])


def test_fx_off_clears_every_enable_of_that_block_only():
    data = program()
    for layer, start in (("piano_a", 180 + 37), ("synth_a", 327 + 328)):
        for bit in p.FX_ENABLE_BITS:
            data = p.set_bits(data, (48 + start) * 8 + bit, 1, 1)
        off = decoded(p.fx_off(data, layer))[layer.split("_")[0]]["fx_a"]
        assert not any(v["enabled"] for v in off.values() if isinstance(v, dict) and "enabled" in v)
    on = decoded(p.fx_off(data, "synth_a"))["piano"]["fx_a"]
    assert on["reverb"]["enabled"]


def test_sample_id_round_trips():
    data = p.with_sample_id(program(), 0x83923254)
    assert p.sample_id(data) == 0x83923254
    assert decoded(data)["synth"]["layer_a"]["sample_id"] == "0x83923254"


def test_piano_fields_sit_where_the_rust_decoder_reads_them():
    data = p.with_piano_field(program(), "piano_a", "name_hash", 0x444EBB81)
    data = p.with_piano_field(data, "piano_a", "dyn_comp", 2)
    assert p.piano_field(data, "piano_a", "name_hash") == 0x444EBB81
    assert p.piano_field(data, "piano_a", "dyn_comp") == 2
    assert p.piano_field(data, "piano_b", "dyn_comp") == 0
    assert p.piano_field(p.with_piano_field(data, "piano_a", "unison", 3), "piano_a", "unison") == 3
    touched = p.with_piano_field(data, "piano_a", "touch", 2)
    d = decoded(touched)["piano"]["layer_a"]
    assert p.piano_field(touched, "piano_a", "dyn_comp") == 2
    assert p.piano_field(touched, "piano_a", "touch") == 2 and d["enabled"] is False
