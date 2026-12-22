"""Moved words of the effect routines' copies (`fx_sim_diff.py`): the FX core 1 and PNO core 1
images keep the instructions of the FX core 2 routine and move its pointer, scratch and table words."""
import re
import struct

TABLE_SPAN = 0x408             # words moved with a table whose address is an `Ix =` immediate


def absolute_dm(image, entry, length):
    """`DM(0x..)` operands of a routine, in instruction order (`tools/sharc_visa.py`)."""
    import sharc_visa

    mem = open(image, 'rb').read()
    parcels = list(struct.unpack('<%dH' % length, mem[entry * 2:(entry + length) * 2]))
    insns, _ = sharc_visa.tile(parcels)
    return [int(x, 16) for _, p in insns for x in re.findall(r'DM\(0x([0-9a-f]+)\)', sharc_visa.decode(p))]


def table_addresses(image, entry, length):
    """DM table addresses loaded as immediates (`I6 = 0xC0BD4`), in instruction order."""
    import sharc_visa

    mem = open(image, 'rb').read()
    parcels = list(struct.unpack('<%dH' % length, mem[entry * 2:(entry + length) * 2]))
    insns, _ = sharc_visa.tile(parcels)
    found = [int(x, 16) for _, p in insns for x in re.findall(r'\bI\d+ = 0x([0-9a-f]+)', sharc_visa.decode(p))]
    return [x for x in found if 0xB0000 <= x < 0x100000]


def table_relocation(base, copy, span=TABLE_SPAN):
    """`{word of the FX core 2 routine's table: word of the copy's}` for the tables that moved."""
    if len(base) != len(copy):
        raise ValueError('the copy has other tables: %d against %d' % (len(copy), len(base)))
    return {a + k: b + k for a, b in zip(base, copy) if a != b for k in range(span)}


def relocation(base, copy):
    """`{address of the FX core 2 routine: address of the copy}` of the absolute DM operands that
    differ: the copies keep the instructions and move their pointer and scratch words."""
    if len(base) != len(copy):
        raise ValueError('the copy has other absolute operands: %d against %d' % (len(copy), len(base)))
    out = {}
    for a, b in zip(base, copy):
        if a != b:
            if out.get(a, b) != b:
                raise ValueError('address %x maps to %x and %x' % (a, out[a], b))
            out[a], out[a + 1] = b, b + 1
    return out


def relocate(cases, moves):
    """The scenarios with the words at moved addresses moved."""
    return [(regs, {moves.get(k, k): v for k, v in mem.items()}, {moves.get(k, k) for k in wr})
            for regs, mem, wr in cases]
