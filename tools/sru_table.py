#!/usr/bin/env python3
"""Generate the ADSP-21489 SRU routing table of `nord-sharc` from the CCES 2.12.1 sources.

Reads, from a CCES install (`--cces` or `NS4_CCES`):

- `System/SourceGenerators/SRU/ADSP-21489-sru.xml`: every SRU register of the DAI (`SRU_*`) and the
  DPI (`SRU2_*`) with its input fields (name, bit range), its reset value and the output signals
  (name, code) each group can route to an input;
- `SHARC/include/def21489.h`: the register addresses (`SRU_CLK0 = 0x2430` ...);
- `SHARC/include/sru21489.h`: the same routing as the `SRU(out, in)` macro sees it (register,
  shift, group of every input; code of every output). It is only used to cross check the XML:
  any register, shift, group or code on which the two disagree is printed and fails the run.

Writes `crates/nord-sharc/src/core/periph/sru_table.rs` (names, bit positions and codes: hardware
facts of the chip, no firmware bytes, D20/D128). Run:

    python tools/sru_table.py [--cces DIR] [--out FILE] [--check]

`--check` compares the generated text with the committed file instead of writing it.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
XML_PATH = "System/SourceGenerators/SRU/ADSP-21489-sru.xml"
DEF_PATH = "SHARC/include/def21489.h"
SRU_PATH = "SHARC/include/sru21489.h"
OUT_PATH = ROOT / "crates/nord-sharc/src/core/periph/sru_table.rs"

# (interface, group) in source-table order; the header names the DPI groups A2, B2, C2.
GROUPS = [
    ("DAI", "A"),
    ("DAI", "B"),
    ("DAI", "C"),
    ("DAI", "D"),
    ("DAI", "E"),
    ("DAI", "F"),
    ("DPI", "A"),
    ("DPI", "B"),
    ("DPI", "C"),
]
HEADER_GROUP = {"DAI": {}, "DPI": {"A": "A2", "B": "B2", "C": "C2"}}


def header_group(interface: str, group: str) -> str:
    return HEADER_GROUP[interface].get(group, group)


class Source:
    """The output signals of one routing group: code to name."""

    def __init__(self, interface: str, group: str, codes: dict[int, str]):
        self.interface, self.group, self.codes = interface, group, codes


class Reg:
    """One SRU register: name, address, reset value, source index, input fields."""

    def __init__(self, name, addr, reset, source, fields):
        self.name, self.addr, self.reset = name, addr, reset
        self.source, self.fields = source, fields


def parse_xml(text: str):
    """(sources, registers) from the SRU XML; registers have no address yet (`addr` is None)."""
    root = ET.fromstring(text)
    sources: list[Source] = []
    regs: list[Reg] = []
    for itf in root.findall("interface"):
        iname = itf.get("name")
        for g in itf.findall("group"):
            gname = g.get("name")
            idx = GROUPS.index((iname, gname))
            assert idx == len(sources), f"group order {iname} {gname}"
            codes: dict[int, str] = {}
            for src in g.findall("source"):
                for sg in src.findall("signal"):
                    code = int(sg.get("code"), 0)
                    if code in codes:
                        raise ValueError(f"{iname} {gname}: code {code:#x} twice")
                    codes[code] = sg.get("name")
            sources.append(Source(iname, gname, codes))
            for r in g.findall("register"):
                fields = [
                    (s.get("name"), int(s.get("startbit")), int(s.get("stopbit")))
                    for s in r.findall("signal")
                ]
                regs.append(
                    Reg(r.get("name").removeprefix("p"), None, int(r.get("reset"), 0), idx, fields)
                )
    return sources, regs


def parse_addresses(def_text: str) -> dict[str, int]:
    """`#define NAME (0xADDR)` of the SRU, SRU2 and DAI registers."""
    out = {}
    for m in re.finditer(r"^\s*#\s*define\s+(SRU2?_\w+)\s+\((0x[0-9A-Fa-f]+)\)", def_text, re.M):
        out[m.group(1)] = int(m.group(2), 16)
    return out


def parse_header(text: str):
    """(inputs, codes) of `sru21489.h`.

    inputs: input name -> (register, shift, group letter as in the header);
    codes: (group letter, output name) -> code."""
    reg = {m.group(1): m.group(2) for m in re.finditer(r"^#define\s+(\w+)_REG\s+(\w+)", text, re.M)}
    shift = {
        m.group(1): int(m.group(2))
        for m in re.finditer(r"^#define\s+(\w+)_SHIFT\s+(\d+)", text, re.M)
    }
    group = {
        m.group(1): m.group(2)
        for m in re.finditer(r"^#define\s+(\w+)_GROUP\s+GROUP_(\w+)", text, re.M)
    }
    inputs = {n: (reg.get(n), shift.get(n), g) for n, g in group.items()}
    codes = {}
    for m in re.finditer(r"^#define\s+(A2|B2|C2|[A-G])_(\w+)\s+(0x[0-9a-fA-F]+)\b", text, re.M):
        codes[(m.group(1), m.group(2))] = int(m.group(3), 16)
    return inputs, codes


def header_name(name: str) -> str:
    """The header spelling of an XML output name (`DAI_LOW` is `LOW`, `MISCB3_O` is `MISC3_O`)."""
    if name in {"DAI_LOW", "DPI_LOW"}:
        return "LOW"
    if name in {"DAI_HIGH", "DPI_HIGH"}:
        return "HIGH"
    if name == "DIT_BLK_START_O":
        return "BLK_START_O"
    return re.sub(r"^MISCB(\d)_O$", r"MISC\1_O", name)


def cross_check(sources, regs, inputs, codes) -> list[str]:
    """Every disagreement between the XML and the macro header."""
    bad: list[str] = []
    for r in regs:
        for name, lo, hi in r.fields:
            h = inputs.get(name)
            if h is None:
                # the XML lists aliases (DAI_INT_28_I for MISCA0_I): the header has the same bits
                continue
            hreg, hshift, hgroup = h
            want = header_group(sources[r.source].interface, sources[r.source].group)
            if hreg != r.name:
                bad.append(f"{name}: register {r.name} (xml) against {hreg} (header)")
            if hshift is not None and hshift != lo:
                bad.append(f"{name}: bit {lo} (xml) against shift {hshift} (header)")
            if hgroup != want and not (hgroup == "G" and name.startswith("INV_")):
                bad.append(f"{name}: group {want} (xml) against {hgroup} (header)")
    for s in sources:
        letter = header_group(s.interface, s.group)
        for code, name in s.codes.items():
            h = codes.get((letter, header_name(name)))
            if h is None:
                bad.append(f"{s.interface} {s.group}: {name} = {code:#x} has no header code")
            elif h != code:
                bad.append(
                    f"{s.interface} {s.group}: {name} = {code:#x} (xml) against {h:#x} (header)"
                )
    return bad


def render(sources, regs) -> str:
    """The Rust text."""
    lines = [
        "// GENERATED by tools/sru_table.py from CCES 2.12.1 (ADSP-21489-sru.xml, def21489.h).",
        "// DO NOT EDIT. Names, bit positions, codes and reset values of the ADSP-21489 SRU/DPI",
        "// registers: chip facts, no firmware bytes (D20, D128).",
        "use super::sru::{Field, RegDef, Source};",
        "",
        "/// The output signals each routing group can select, in `GROUPS` order",
        "/// (DAI A..F, DPI A..C), as `(code, name)`.",
        "pub(super) const SOURCES: [Source; 9] = [",
    ]
    for s in sources:
        lines.append(f"    Source {{ interface: \"{s.interface}\", group: '{s.group}', codes: &[")
        for code in sorted(s.codes):
            lines.append(f'        ({code:#04x}, "{s.codes[code]}"),')
        lines.append("    ] },")
    lines += [
        "];",
        "",
        "/// Every SRU register: address, reset value, source index and input fields.",
        "pub(super) const REGS: &[RegDef] = &[",
    ]
    for r in sorted(regs, key=lambda r: r.addr):
        lines.append(
            f'    RegDef {{ name: "{r.name}", addr: {r.addr:#06x}, reset: {r.reset:#010x}, '
            f"source: {r.source}, fields: &["
        )
        for name, lo, hi in r.fields:
            lines.append(f'        Field {{ name: "{name}", lo: {lo}, hi: {hi} }},')
        lines.append("    ] },")
    lines.append("];")
    return "\n".join(lines) + "\n"


def generate(cces: Path) -> tuple[str, list[str]]:
    sources, regs = parse_xml((cces / XML_PATH).read_text(errors="replace"))
    addr = parse_addresses((cces / DEF_PATH).read_text(errors="replace"))
    for r in regs:
        if r.name not in addr:
            raise ValueError(f"{r.name}: no address in def21489.h")
        r.addr = addr[r.name]
    inputs, codes = parse_header((cces / SRU_PATH).read_text(errors="replace"))
    return render(sources, regs), cross_check(sources, regs, inputs, codes)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cces", default=os.environ.get("NS4_CCES", DEFAULT_CCES))
    ap.add_argument("--out", default=str(OUT_PATH))
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args(argv)
    text, bad = generate(Path(a.cces))
    for b in bad:
        print("MISMATCH", b)
    out = Path(a.out)
    if a.check:
        same = out.exists() and out.read_text(encoding="utf-8").replace("\r\n", "\n") == text
        print("up to date" if same else "stale: rerun tools/sru_table.py")
        return 0 if same and not bad else 1
    out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {out} ({len(text.splitlines())} lines), {len(bad)} header mismatches")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
