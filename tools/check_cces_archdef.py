#!/usr/bin/env python3
"""Checks the memory map and register codes of `crates/nord-sharc` against the CCES 2.12.1 ArchDef.

    python tools/check_cces_archdef.py [--cces DIR]

Reads `System/ArchDef/ADSP-21489-memory.xml` from the local CCES install (never copied into the
repository, D20): its `memory-translation` alias sets give, for each address space (core MMRs,
the four L1 blocks as 16, 32, 48 and 64 bit views, SDRAM and asynchronous memory), the address
range of every width. The tool compares them with the constants of `memory.rs`, `isa.rs`,
`sdram.rs` and `mod.rs`. `System/ArchDef/ADSP-214xx-core.xml` lists every universal register
with its 7-bit code; the tool compares them with `ureg_name` of `visa/regs.rs`. It prints one line
per difference and exits 1 on any. `System/ArchDef/ADSP-2148x-extended.xml` lists the IOP
registers with their data-memory address; every `const NAME: u32 = 0x...;` of the crate whose
name is an IOP register must carry that address.
"""

import argparse
import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
ROOT = Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "nord-sharc" / "src" / "core"
MEMORY_XML = "System/ArchDef/ADSP-21489-memory.xml"
CORE_XML = "System/ArchDef/ADSP-214xx-core.xml"
IOP_XML = "System/ArchDef/ADSP-2148x-extended.xml"


def parse_alias_sets(text: str) -> list[list[dict]]:
    """Each `alias-set` as a list of `{start, end, width}` ranges (addresses as integers)."""
    root = ET.fromstring(text)
    sets = []
    for alias in root.iter("alias-set"):
        ranges = []
        for r in alias.iter("range"):
            ranges.append(
                {
                    "start": int(r.get("start"), 16),
                    "end": int(r.get("end"), 16),
                    "width": int(r.get("width")),
                }
            )
        sets.append(ranges)
    return sets


def rust_int(src: str, pattern: str) -> int:
    m = re.search(pattern, src)
    if not m:
        raise ValueError(f"constant not found: {pattern}")
    return int(m.group(1).replace("_", ""), 16)


def rust_range(src: str, name: str) -> tuple[int, int]:
    m = re.search(
        rf"const {name}: std::ops::Range<u32> = ([0-9a-fA-FxX_]+)\.\.([0-9a-fA-FxX_]+);", src
    )
    if not m:
        raise ValueError(f"range not found: {name}")
    return int(m.group(1).replace("_", ""), 16), int(m.group(2).replace("_", ""), 16)


def ranges_of(sets: list[list[dict]], width: int, first: int, last: int) -> list[tuple[int, int]]:
    """The `width`-bit ranges of the alias sets that lie in `[first, last]`."""
    return [
        (r["start"], r["end"] + 1)
        for s in sets
        for r in s
        if r["width"] == width and first <= r["start"] and r["end"] <= last
    ]


def check(xml_text: str, memory_rs: str, isa_rs: str, sdram_rs: str, mod_rs: str) -> list[str]:
    """Differences found, empty when the model's map agrees with the ArchDef."""
    bad = []
    sets = parse_alias_sets(xml_text)
    # core MMRs: the IOP window
    mmr = [r for s in sets for r in s if r["start"] == 0 and r["width"] == 32]
    iop = rust_int(mod_rs, r"const IOP_WORDS: usize = ([0-9a-fA-FxX_]+);")
    if not mmr or mmr[0]["end"] + 1 != iop:
        bad.append(f"IOP window: ArchDef {[hex(m['end'] + 1) for m in mmr]}, model {iop:#x}")
    # L1 short words: the four 16-bit block views are contiguous and equal SHORT_WORDS
    shorts = sorted(ranges_of(sets, 16, 0x100000, 0x1FFFFF))
    lo, hi = rust_range(memory_rs, "SHORT_WORDS")
    if not shorts or shorts[0][0] != lo or shorts[-1][1] != hi:
        bad.append(
            f"short-word window: ArchDef {shorts[:1]}..{shorts[-1:]}, model {lo:#x}..{hi:#x}"
        )
    if any(a[1] != b[0] for a, b in zip(shorts, shorts[1:])):
        bad.append("the 16-bit L1 block views are not contiguous")
    # L1 normal words: SRAM_WORDS lies inside the 32-bit block views
    words = sorted(ranges_of(sets, 32, 0x80000, 0xFFFFF))
    lo, hi = rust_range(memory_rs, "SRAM_WORDS")
    if not words or not (words[0][0] <= lo and hi <= words[-1][1]):
        bad.append(
            f"SRAM_WORDS {lo:#x}..{hi:#x} not inside the 32-bit L1 views {words[:1]}..{words[-1:]}"
        )
    # 48-bit space of block 0 holds ISA_BASE
    isa = rust_int(isa_rs, r"const ISA_BASE: u32 = ([0-9a-fA-FxX_]+);")
    b0 = [r for s in sets for r in s if r["width"] == 48 and r["start"] == 0x80000]
    if not b0 or not (b0[0]["start"] <= isa <= b0[0]["end"]):
        bad.append(
            f"ISA_BASE {isa:#x} not inside the block 0 48-bit space "
            f"{[(hex(r['start']), hex(r['end'])) for r in b0]}"
        )
    # the external delay-line window lies in the 32-bit SDRAM/async space
    base = rust_int(sdram_rs, r"pub const BASE: u32 = ([0-9a-fA-FxX_]+);")
    size = rust_int(sdram_rs, r"pub const WORDS: u32 = ([0-9a-fA-FxX_]+);")
    ext = [r for s in sets for r in s if r["width"] == 32 and r["start"] == 0x200000]
    if not ext or not (ext[0]["start"] <= base and base + size - 1 <= ext[0]["end"]):
        bad.append(f"external window {base:#x}+{size:#x} not inside the 32-bit external space")
    return bad


def parse_universal_registers(text: str) -> dict[int, str]:
    """Universal register code -> upper-case name from `REG_TYPE_UNIV` entries of the core XML."""
    out = {}
    for m in re.finditer(
        r'<register name="(\w+)"[^>]*?type="REG_TYPE_UNIV"[^>]*?index="(0x[0-9A-Fa-f]+)"', text
    ):
        out[int(m.group(2), 16)] = m.group(1).upper()
    return out


def rust_name_arrays(regs_rs: str) -> tuple[list[str], list[str], list[str]]:
    """`SYS6`, `SYS7` and `UREG_GROUPS` of `visa/regs.rs` as lists of names."""
    out = []
    for name in ("SYS6", "SYS7", "UREG_GROUPS"):
        m = re.search(rf"const {name}: \[&str; \d+\] = \[(.*?)\];", regs_rs, re.S)
        if not m:
            raise ValueError(f"array not found: {name}")
        out.append(re.findall(r'"([^"]*)"', m.group(1)))
    return out[0], out[1], out[2]


def model_ureg_name(code: int, sys6: list[str], sys7: list[str], groups: list[str]) -> str:
    """Mirror of `visa::regs::ureg_name`, kept in step by the tests of `regs.rs`."""
    group, num = (code >> 4) & 7, code & 15
    if group <= 5:
        return f"{groups[group]}{num}"
    return (sys6 if group == 6 else sys7)[num].upper()


def check_registers(core_xml: str, regs_rs: str) -> list[str]:
    """Universal registers whose code or name differs between the ArchDef and the model."""
    bad = []
    sys6, sys7, groups = rust_name_arrays(regs_rs)
    arch = parse_universal_registers(core_xml)
    if len(arch) < 100:
        bad.append(f"only {len(arch)} universal registers found in the ArchDef")
    for code, name in sorted(arch.items()):
        if code > 0x7F:
            continue
        mine = model_ureg_name(code, sys6, sys7, groups)
        if mine != name:
            bad.append(f"register {code:#04x}: ArchDef {name}, model {mine}")
    return bad


def parse_iop_registers(text: str) -> dict[str, int]:
    """IOP register name -> data-memory address (registers with a `read-address`)."""
    out = {}
    for m in re.finditer(r'<register name="(\w+)"[^>]*?read-address="(0x[0-9A-Fa-f]+)"', text):
        out[m.group(1).upper()] = int(m.group(2), 16)
    return out


def check_iop_constants(iop_xml: str, sources: dict[str, str]) -> tuple[list[str], int]:
    """Differences and the number of constants compared, over `{file name: Rust text}`."""
    regs = parse_iop_registers(iop_xml)
    bad, compared = [], 0
    for name, text in sources.items():
        for m in re.finditer(r"const ([A-Z][A-Z0-9_]*): u32 = (0x[0-9A-Fa-f_]+);", text):
            const, value = m.group(1), int(m.group(2).replace("_", ""), 16)
            if const in regs:
                compared += 1
                if regs[const] != value:
                    bad.append(f"{name}: {const} = {value:#x}, ArchDef {regs[const]:#x}")
    return bad, compared


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cces", default=os.environ.get("NS4_CCES", DEFAULT_CCES))
    args = ap.parse_args(argv)
    try:
        xml_text = (Path(args.cces) / MEMORY_XML).read_text(encoding="utf-8", errors="replace")
        core_xml = (Path(args.cces) / CORE_XML).read_text(encoding="utf-8", errors="replace")
        iop_xml = (Path(args.cces) / IOP_XML).read_text(encoding="utf-8", errors="replace")
    except OSError as e:
        print(f"CCES ArchDef not readable: {e}", file=sys.stderr)
        return 2
    src = {
        n: (CORE / n).read_text(encoding="utf-8")
        for n in ("memory.rs", "isa.rs", "sdram.rs", "mod.rs")
    }
    bad = check(xml_text, src["memory.rs"], src["isa.rs"], src["sdram.rs"], src["mod.rs"])
    regs_rs = (ROOT / "crates" / "nord-sharc" / "src" / "visa" / "regs.rs").read_text(
        encoding="utf-8"
    )
    bad += check_registers(core_xml, regs_rs)
    crate = ROOT / "crates" / "nord-sharc" / "src"
    sources = {
        str(p.relative_to(crate)): p.read_text(encoding="utf-8") for p in crate.rglob("*.rs")
    }
    iop_bad, compared = check_iop_constants(iop_xml, sources)
    bad += iop_bad
    print(f"{compared} IOP register constants compared")
    for b in bad:
        print("DIFF", b)
    print(
        "memory map and registers checked against CCES ArchDef: "
        + ("OK" if not bad else f"{len(bad)} difference(s)")
    )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
