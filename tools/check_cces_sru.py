#!/usr/bin/env python3
"""Decodes the ADSP-21489 DAI/DPI signal-routing (SRU) register writes into named routes.

    python tools/check_cces_sru.py [--cces DIR] [--log FILE]... [--table]

Reads `SHARC/include/sru21489.h` and `SHARC/include/def21489.h` of the local CCES install and
`System/SourceGenerators/SRU/ADSP-21489-sru.xml` (never copied into the repository, D20). The header
gives, for every routable input, its group, SRU register and bit shift, and for every group the
code of every source signal; the XML gives the same group tables, and the tool checks the two
against each other (one line per difference, exit 1 on any).

`--log FILE` takes the output of `sharc-run IMAGE ENTRY STEPS --watch ADDR` (one run per SRU
register; the logs may be concatenated, `# NAME` lines label an image). A register that was written
is decoded field by field: every input of that register is printed with the name of the source its
field selects. A register never written is reported as such, because a field of 0 would otherwise
read as pin buffer 1. `--table` prints the signal counts of the header and the XML.

Only addresses, values and signal names are printed; no firmware bytes or vendor text.
"""

import argparse
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
HEADER = "SHARC/include/sru21489.h"
DEF_HEADER = "SHARC/include/def21489.h"
SRU_XML = "System/SourceGenerators/SRU/ADSP-21489-sru.xml"

# Group letters of the header in the order of the 9 `<group>` elements of the XML (DAI A..F, then
# the DPI groups A, B and C, which the header calls A2, B2 and C2).
XML_GROUP_ORDER = ["A", "B", "C", "D", "E", "F", "A2", "B2", "C2"]
GROUPS = ("A2", "B2", "C2", "A", "B", "C", "D", "E", "F", "G")
NONE_CODE = 0xFFFFFFFF  # header placeholder for "this output cannot reach this group"


def parse_int(text: str) -> int:
    return int(text.replace("_", ""), 0)


def parse_registers(def_text: str) -> dict[str, int]:
    """`SRU_*` and `SRU2_*` register names with their DM address (`def21489.h`)."""
    return {
        m.group(1): parse_int(m.group(2))
        for m in re.finditer(
            r"^#define\s+(SRU2?_[A-Z0-9_]+)\s+\((0x[0-9A-Fa-f]+)\)", def_text, re.M
        )
    }


def parse_header(text: str) -> dict:
    """Inputs (`group`, `reg`, `shift`), group masks and group code tables of `sru21489.h`."""
    inputs: dict[str, dict] = {}
    for m in re.finditer(r"^#define\s+([A-Z0-9_]+)_I_(GROUP|REG|SHIFT)\s+(\S+)", text, re.M):
        name, key, val = m.group(1), m.group(2).lower(), m.group(3)
        e = inputs.setdefault(name, {})
        if key == "group":
            e[key] = val.removeprefix("GROUP_")
        elif key == "reg":
            e[key] = val
        else:
            e[key] = parse_int(val)
    masks = {
        m.group(1): parse_int(m.group(2))
        for m in re.finditer(r"^#define\s+MASK_([A-Z0-9]+)\s+(0x[0-9A-Fa-f]+)", text, re.M)
    }
    codes: dict[str, dict[str, int]] = {g: {} for g in GROUPS}
    pat = re.compile(
        rf"^#define\s+({'|'.join(GROUPS)})_([A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+)\s*(?:/|$)", re.M
    )
    for m in pat.finditer(text):
        code = parse_int(m.group(3))
        if code != NONE_CODE:
            codes[m.group(1)][m.group(2)] = code
    return {"inputs": inputs, "masks": masks, "codes": codes}


def parse_xml(text: str) -> dict:
    """Peripheral signal names and the 9 group code tables of `ADSP-21489-sru.xml`."""
    root = ET.fromstring(text)
    peripherals = {
        p.get("name"): [s.get("name") for s in p.iter("signal")] for p in root.iter("peripheral")
    }
    groups = []
    for g in root.iter("group"):
        groups.append(
            {s.get("name"): parse_int(s.get("code")) for s in g.iter("signal") if s.get("code")}
        )
    return {"peripherals": peripherals, "groups": groups}


def norm(name: str) -> str:
    """Header and XML spell a few signals differently: `LOW`/`HIGH` with and without the
    `DAI_`/`DPI_` prefix, `MISCB<n>_O` / `MISC<n>_O`, `DIT_BLK_START_O` / `BLK_START_O`."""
    name = re.sub(r"^D(AI|PI)_(LOW|HIGH)$", r"\2", name)
    name = re.sub(r"^MISCB(\d)_O$", r"MISC\1_O", name)
    return name.replace("DIT_BLK_START_O", "BLK_START_O")


def cross_check(hdr: dict, xml: dict) -> tuple[list[str], list[str]]:
    """`(conflicts, one_sided)`: signals both files list with different codes (fatal), and
    signals only one of them lists (information)."""
    bad, info = [], []
    if len(xml["groups"]) != len(XML_GROUP_ORDER):
        return [f"XML has {len(xml['groups'])} groups, expected {len(XML_GROUP_ORDER)}"], []
    for letter, table in zip(XML_GROUP_ORDER, xml["groups"]):
        x = {norm(k): v for k, v in table.items()}
        h = {norm(k): v for k, v in hdr["codes"][letter].items()}
        for k in sorted(set(x) | set(h)):
            if k in x and k in h and x[k] != h[k]:
                bad.append(f"group {letter}: {k} header {h[k]} xml {x[k]}")
            elif k not in x or k not in h:
                info.append(f"group {letter}: {k} only in {'header' if k in h else 'xml'}")
    return bad, info


def names_check(hdr: dict, xml: dict) -> list[str]:
    """Input signals of the XML peripherals that the header does not route (or the reverse)."""
    xml_inputs = {s[:-2] for sig in xml["peripherals"].values() for s in sig if s.endswith("_I")}
    xml_inputs = {s for s in xml_inputs if not s.startswith("INV_")}
    return [f"input {n}: xml only" for n in sorted(xml_inputs - set(hdr["inputs"]))]


def parse_log(text: str) -> dict[str, dict[int, list[int]]]:
    """`{image: {address: [values written in order]}}` from `sharc-run --watch` output."""
    out: dict[str, dict[int, list[int]]] = {}
    image = ""
    for line in text.splitlines():
        if line.startswith("# "):
            image = line[2:].strip()
            continue
        m = re.match(r"write DM\((0x[0-9a-fA-F]+)\) = (0x[0-9a-fA-F]+)", line)
        if m:
            out.setdefault(image, {}).setdefault(int(m.group(1), 16), []).append(
                int(m.group(2), 16)
            )
    return out


def source_name(hdr: dict, group: str, code: int) -> str:
    for k, v in hdr["codes"][group].items():
        if v == code:
            return k
    return f"?{code:#x}"


def decode_register(
    hdr: dict, regs: dict[str, int], addr: int, value: int
) -> list[tuple[str, str, int, str]]:
    """`(input, register, code, source)` of every input of the register at `addr` whose field is
    not 0 (code 0 is the reset routing: pin buffer 1, or LOW). The header lists each `DAI_PBEN<n>`
    input a second time as `PBEN<n>`; only the first is kept."""
    rows = []
    for name, e in hdr["inputs"].items():
        if regs.get(e["reg"]) != addr or re.fullmatch(r"PBEN\d+", name):
            continue
        code = (value >> e["shift"]) & hdr["masks"][e["group"]]
        if code:
            rows.append((name, e["reg"], code, source_name(hdr, e["group"], code)))
    rows.sort(key=lambda r: (hdr["inputs"][r[0]]["shift"], r[0]))
    return rows


def report(
    hdr: dict, regs: dict[str, int], logs: dict[str, dict[int, list[int]]], names: dict[int, str]
) -> str:
    """Text report: per image, every SRU register written (count, final value, routes with a
    non-zero field), the SRU registers never written, and any other watched register."""
    lines = []
    by_addr = {a: n for n, a in regs.items()}
    for image, writes in logs.items():
        lines.append(f"## {image or 'log'}")
        unwritten = [by_addr[a] for a in sorted(by_addr) if a not in writes]
        for addr in sorted(by_addr):
            vals = writes.get(addr)
            if vals:
                lines.append(
                    f"{by_addr[addr]} {addr:#06x}: {len(vals)} writes, final {vals[-1]:#010x}"
                )
                for name, _, code, src in decode_register(hdr, regs, addr, vals[-1]):
                    lines.append(f"    {name}_I <- {src} ({code:#04x})")
        lines.append("never written: " + (", ".join(unwritten) or "none"))
        for addr in sorted(a for a in writes if a not in by_addr):
            vals = writes[addr]
            lines.append(
                f"{names.get(addr, '?')} {addr:#06x}: {len(vals)} writes, final {vals[-1]:#010x}"
            )
    return "\n".join(lines)


def parse_names(def_text: str) -> dict[int, str]:
    """First register name of every `#define NAME (0xADDR)` of `def21489.h`."""
    out: dict[int, str] = {}
    for m in re.finditer(r"^#define\s+([A-Z][A-Z0-9_]*)\s+\((0x[0-9A-Fa-f]+)\)", def_text, re.M):
        out.setdefault(parse_int(m.group(2)), m.group(1))
    return out


def load(cces: Path) -> tuple[dict, dict, dict[str, int], dict[int, str]]:
    def read(rel: str) -> str:
        return (cces / rel).read_text(encoding="utf-8", errors="replace")

    d = read(DEF_HEADER)
    return parse_header(read(HEADER)), parse_xml(read(SRU_XML)), parse_registers(d), parse_names(d)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--cces", default=DEFAULT_CCES)
    ap.add_argument("--log", action="append", default=[], help="sharc-run --watch output")
    ap.add_argument("--table", action="store_true", help="print the table sizes")
    args = ap.parse_args()
    cces = Path(args.cces)
    if not (cces / HEADER).exists():
        print(f"{cces / HEADER} not found: CCES not installed, nothing to check", file=sys.stderr)
        return 0
    hdr, xml, regs, names = load(cces)
    bad, info = cross_check(hdr, xml)
    for b in bad:
        print(b)
    for i in info + names_check(hdr, xml):
        print(f"note: {i}")
    if args.table:
        print(
            f"inputs {len(hdr['inputs'])}, registers {len(regs)}, "
            + ", ".join(f"{g} {len(hdr['codes'][g])}" for g in GROUPS)
        )
    if args.log:
        text = "\n".join(Path(p).read_text() for p in args.log)
        print(report(hdr, regs, parse_log(text), names))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
