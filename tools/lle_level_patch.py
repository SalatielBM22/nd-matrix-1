"""Patch layer levels, FX enables and the sample id of a `.ns4p` file, bit by bit.

`ns4 convert` of an unedited program is not byte identical, so a level sweep that went through JSON
would change more than the level. These helpers write only the named field and the header CRC.

Bit layout (VERIFIED against `tools/ns4_inspect.py::decode_{organ,piano,synth,fx}_payload`, test
`tools/tests/test_lle_level_patch.py`): a 48-byte header, then the payload with the organ block at
byte 45, piano at 180, synth at 327. The header CRC at byte 24 is `crc32(file[44:])` (VERIFIED on
`Astoria Grand.ns4p` of the v1.66 factory bank). No firmware data is read or written here.
"""

from __future__ import annotations

import struct
import zlib

HEADER = 48
#: Byte offsets of the section blocks inside the payload.
BLOCK = {"organ": 45, "piano": 180, "synth": 327}
#: Bit of the 7-bit level inside its section block.
LEVEL_BIT = {
    "organ_a": 14,
    "organ_b": 45,
    "piano_a": 14,
    "piano_b": 45,
    "synth_a": 18,
    "synth_b": 49,
    "synth_c": 80,
}
#: FX block byte offset inside its section block, piano layers A, B and synth layers A, B, C.
FX_BLOCK = {"piano_a": 37, "piano_b": 92, "synth_a": 328, "synth_b": 383, "synth_c": 438}
#: Enable bits inside one 55-byte FX block: mod1, mod2, amp/EQ, compressor, delay, reverb.
FX_ENABLE_BITS = (8, 76, 143, 231, 240, 371)
#: Bit of the 32-bit sample id of synth layer A inside the synth block (layer base 248 + 32).
SAMPLE_ID_BIT = 280


def set_bits(data: bytes, bit: int, width: int, value: int) -> bytes:
    """`data` with `width` bits at file bit offset `bit` (MSB first) set to `value`."""
    if not 0 <= value < (1 << width):
        raise ValueError(f"value {value} does not fit {width} bits")
    out = bytearray(data)
    for i in range(width):
        p = bit + i
        mask = 1 << (7 - p % 8)
        out[p // 8] &= ~mask
        if (value >> (width - 1 - i)) & 1:
            out[p // 8] |= mask
    return bytes(out)


def get_bits(data: bytes, bit: int, width: int) -> int:
    value = 0
    for p in range(bit, bit + width):
        value = (value << 1) | ((data[p // 8] >> (7 - p % 8)) & 1)
    return value


def seal(data: bytes) -> bytes:
    """`data` with the header CRC recomputed."""
    out = bytearray(data)
    struct.pack_into("<I", out, 24, zlib.crc32(bytes(out[44:])))
    return bytes(out)


def _level_bit(layer: str) -> int:
    return (HEADER + BLOCK[layer.split("_")[0]]) * 8 + LEVEL_BIT[layer]


def level_of(data: bytes, layer: str) -> int:
    """Stored 7-bit level of a layer."""
    return get_bits(data, _level_bit(layer), 7)


def with_levels(data: bytes, levels: dict[str, int]) -> bytes:
    for layer, value in levels.items():
        data = set_bits(data, _level_bit(layer), 7, value)
    return seal(data)


def isolate(data: bytes, layer: str, level: int) -> bytes:
    """`data` with `layer` at `level` and every other layer of the program at level 0 (muted)."""
    return with_levels(data, {name: (level if name == layer else 0) for name in LEVEL_BIT})


def fx_off(data: bytes, layer: str) -> bytes:
    """`data` with every effect of the layer's FX block switched off."""
    base = (HEADER + BLOCK[layer.split("_")[0]] + FX_BLOCK[layer]) * 8
    for bit in FX_ENABLE_BITS:
        data = set_bits(data, base + bit, 1, 0)
    return seal(data)


def sample_id(data: bytes) -> int:
    return get_bits(data, (HEADER + BLOCK["synth"]) * 8 + SAMPLE_ID_BIT, 32)


def with_sample_id(data: bytes, value: int) -> bytes:
    return seal(set_bits(data, (HEADER + BLOCK["synth"]) * 8 + SAMPLE_ID_BIT, 32, value))


#: `(bit inside the layer block, width)`; the layer block starts at piano bit 104 (A) or 200 (B).
#: VERIFIED against `crates/nord-core/src/cbin/piano_preset.rs::unpack_piano_layer_block`, test
#: `tools/tests/test_lle_level_patch.py`.
PIANO_FIELD = {"name_hash": (28, 32), "touch": (63, 2), "unison": (65, 2), "dyn_comp": (67, 2)}
PIANO_LAYER_BASE = {"piano_a": 104, "piano_b": 200}


def _piano_bit(layer: str, field: str) -> tuple[int, int]:
    offset, width = PIANO_FIELD[field]
    return (HEADER + BLOCK["piano"]) * 8 + PIANO_LAYER_BASE[layer] + offset, width


def piano_field(data: bytes, layer: str, field: str) -> int:
    return get_bits(data, *_piano_bit(layer, field))


def with_piano_field(data: bytes, layer: str, field: str, value: int) -> bytes:
    bit, width = _piano_bit(layer, field)
    return seal(set_bits(data, bit, width, value))
