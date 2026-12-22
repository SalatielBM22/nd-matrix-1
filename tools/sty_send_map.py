#!/usr/bin/env python3
"""Which DSP words each `\\0sty` field of a sample reaches (OQ77).

`sty_apply_map.py` shows where the apply routine puts each field in the synth layer's parameter
block. The block is split into groups, and each group object holds a reader function at `+4`. The
harness key press does not run them, so this tool calls each one with the block address and
collects the messages. It then changes one parsed field at a time and lists the words that differ.

    uv run --with unicorn --with capstone python tools/sty_send_map.py \\
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \\
        --cache target/keydown.snap --ns4b FACTORY.ns4b --member "Samp Lib/...nsmp4" \\
        --csv docs/research/data/sty-send-map.csv
"""

from __future__ import annotations

import argparse
import struct
import sys
import zipfile
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import sty_apply_map as am

# VERIFIED (run): the `+4` word of the eight group objects that the block's pointer slots name, with
# the first block slot of each group.
SENDERS = {
    0xC01BD218: 0x44,
    0xC01BD084: 0x58,
    0xC01BCD2C: 0x6C,
    0xC01BF77C: 0x80,
    0xC01BF400: 0xF4,
    0xC01BC5C0: 0x140,
    0xC01BE108: 0x17C,
    0xC01BBE4C: 0x1D8,
}
# Two probe values per field kind: a change that either one shows is reported.
BYTE_PROBES, WORD_PROBES = (1, 100), (10, 2000)
CSV_HEADER = (
    "struct_offset,sty_byte,value,sender,chip,core,first_dm,last_dm,words,example_old,example_new"
)


Dest = tuple[str, int, int]  # receiving chip, core, DM word


def changed_words(before: dict[Dest, int], after: dict[Dest, int]) -> list[tuple[Dest, int, int]]:
    """`(destination, old, new)` for every word whose last sent value differs (missing: -1)."""
    return [
        (a, before.get(a, -1), after.get(a, -1))
        for a in sorted(set(before) | set(after))
        if before.get(a) != after.get(a)
    ]


def csv_rows(offset: int, value: int, sender: int, words: list[tuple[Dest, int, int]]) -> list[str]:
    """One CSV line per receiving chip and core of one sender's changed words."""
    byte = am.sty_byte(offset)
    head = f"{offset:#x},{'' if byte is None else byte},{value},{sender:#010x}"
    by_dsp: dict[tuple[str, int], list[tuple[int, int, int]]] = {}
    for (chip, core, dm), old, new in words:
        by_dsp.setdefault((chip, core), []).append((dm, old, new))
    return [
        f"{head},{chip},{core},{w[0][0]:#x},{w[-1][0]:#x},{len(w)},{w[0][1]:#x},{w[0][2]:#x}"
        for (chip, core), w in by_dsp.items()
    ]


def probe(ns: argparse.Namespace) -> list[str]:  # pragma: no cover - needs local firmware
    import arm_edit_capture as ec
    import arm_sample_probe as sp
    import arm_sy_voice as sy
    import unicorn

    with zipfile.ZipFile(ns.ns4b) as archive:
        data = archive.read(ns.member)
    objects: list[int] = []
    load = sp.load_sample

    def load_and_note(emu, *args):  # noqa: ANN001, ANN202
        emu.uc.hook_add(
            unicorn.UC_HOOK_CODE,
            lambda *_: objects.append(emu.reg(0) - am.STRUCT),
            begin=0xC01D2988,
            end=0xC01D2988,
        )
        return load(emu, *args)

    sp.load_sample = load_and_note
    setup, _store = sy.boot_sample_rig(ns.code, ns.sram, ns.cache, data)
    emu = setup.emu
    lay = emu.read32(sp.SYNTH_LAYER_TABLE)
    block, parsed = lay + am.BLOCK, objects[0] + am.STRUCT
    base = bytes(emu.uc.mem_read(parsed, am.STRUCT_LEN))
    if ns.set_field:
        offset, value = (int(x, 0) for x in ns.set_field.split("="))
        base = base[:offset] + struct.pack("<I", value) + base[offset + 4 :]
    layer = bytes(emu.uc.mem_read(lay, 0x1000))

    def run(offset: int | None, value: int = 0) -> dict[int, dict[Dest, int]]:
        emu.uc.mem_write(lay, layer)
        emu.uc.mem_write(parsed, base)
        if offset is not None:
            emu.uc.mem_write(parsed + offset, struct.pack("<I", value))
        ec.ast.call_preserving(emu, am.APPLY, block, parsed, max_insns=5_000_000)
        sent = {}
        for sender in SENDERS:
            emu.clear_messages()
            ec.ast.call_preserving(emu, sender, block, max_insns=5_000_000)
            sent[sender] = {(m.chip, m.core, m.dm_word): m.word2 for m in emu.messages}
        return sent

    before = run(None)
    if run(None) != before:
        raise SystemExit("baseline is not repeatable")
    rows = []
    for offset in range(0, am.STRUCT_LEN, 4):
        if am.sty_byte(offset) is None:
            continue
        for value in WORD_PROBES if am.is_word_field(offset) else BYTE_PROBES:
            after = run(offset, value)
            for sender in SENDERS:
                words = changed_words(before[sender], after[sender])
                if words:
                    rows += csv_rows(offset, value, sender, words)
    print("words sent per sender:", {f"{s:#x}": len(w) for s, w in before.items()})
    return rows


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path, required=True)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--member", required=True)
    ap.add_argument("--csv", type=Path, required=True)
    ap.add_argument("--set-field", help="OFFSET=VALUE set in the struct for every run (a gate)")
    ns = ap.parse_args(argv)
    rows = probe(ns)
    ns.csv.write_text(CSV_HEADER + "\n" + "".join(r + "\n" for r in rows), encoding="utf-8")
    print(f"{len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
