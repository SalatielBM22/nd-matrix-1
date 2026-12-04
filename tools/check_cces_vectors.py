#!/usr/bin/env python3
"""Checks the interrupt model of `crates/nord-sharc` against the CCES 2.12.1 sources.

    python tools/check_cces_vectors.py [--cces DIR]

Reads two vendor files from the local CCES install (never copied into the repository, D20):
`SHARC/lib/src/crt_src/int_vector_code_214xx.asm` (the ADSP-214xx vector table: vector order,
which vectors push the status stack in hardware) and `SHARC/include/def21489.h` (IRPTL/LIRPTL
bit of every interrupt). It compares them with `NAMES`, `PUSHES_STATUS` and `slot()` of
`vectors.rs` / `interrupts.rs`, prints one line per check and exits 1 on any difference.
"""

import argparse
import os
import re
import sys
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
ROOT = Path(__file__).resolve().parent.parent
CORE = ROOT / "crates" / "nord-sharc" / "src" / "core"
VECTOR_TABLE = "SHARC/lib/src/crt_src/int_vector_code_214xx.asm"
HEADER = "SHARC/include/def21489.h"
TABLE_215 = "SHARC/lib/src/crt_src/int_vector_code_SC5XX.asm"
IRQ_H_215 = "SHARC/include/interrupt.h"


def parse_vector_table(text: str) -> list[tuple[int, str, bool]]:
    """`(vector number, name, pushes STS in hardware)` from the vector-table source, in order.

    Every `INT`, `INT_IRQ`, `INT_JUMP` or `RESERVED_INTERRUPT` entry is one vector of four words,
    numbered from the `___int_EMUI` entry (0). The `#if` pair of `CB7I` counts once. Each entry's
    `// 0xNN` comment (vector * 4) is checked against the running number.
    """
    out = []
    names_seen = []
    for line in text.splitlines():
        m = re.match(r"\s*(INT_IRQ|INT_JUMP|INT)\((\w+)", line)
        if m:
            name, irq = m.group(2), m.group(1) == "INT_IRQ"
        elif re.match(r"\s*RESERVED_INTERRUPT", line):
            name, irq = "RSV", False
        elif re.match(r"\s*___int_EMUI:", line):
            name, irq = "EMUI", False
        else:
            continue
        if names_seen and names_seen[-1] == name:
            continue
        names_seen.append(name)
        out.append((len(out), name, irq))
        off = re.search(r"//\s*0x([0-9a-fA-F]+)", line)
        if off and int(off.group(1), 16) // 4 != len(out) - 1:
            raise ValueError(
                f"{name}: comment offset {off.group(1)} disagrees with entry {len(out) - 1}"
            )
    return out


def parse_header_bits(text: str) -> dict[str, tuple[str, int]]:
    """Interrupt name -> (`IRPTL` or `LIRPTL`, bit) from the register defines of the header."""
    reg = None
    bits = {}
    for line in text.splitlines():
        if "LIRPTL register" in line:
            reg = "LIRPTL"
        elif re.search(r"/\*\s*IRPTL\b|IRPTL register", line) and "LIRPTL" not in line:
            reg = "IRPTL"
        m = re.match(r"#define\s+(\w+I)\s+\(BIT_(\d+)\)", line)
        if m and reg:
            bits.setdefault(m.group(1), (reg, int(m.group(2))))
    return bits


def rust_names(src: str) -> list[str]:
    body = re.search(r"const NAMES: \[&str; VECTOR_COUNT\] = \[(.*?)\];", src, re.S).group(1)
    return re.findall(r'"(\w+)"', body)


def rust_pushes(src: str) -> list[int]:
    m = re.search(r"const PUSHES_STATUS: \[u8; \d+\] = \[(.*?)\];", src)
    return [int(x) for x in m.group(1).split(",")]


def rust_slot(v: int) -> tuple[str, int]:
    """Mirror of `vectors::slot`, kept in step by `vectors.rs` tests."""
    if v <= 16:
        return "IRPTL", v
    if 17 <= v <= 24:
        return "LIRPTL", v - 17
    if 25 <= v <= 27:
        return "IRPTL", v - 8
    if v in (28, 29):
        return "LIRPTL", v - 20
    return "IRPTL", v - 10


def check(table_text: str, header_text: str, vectors_rs: str, interrupts_rs: str) -> list[str]:
    """Differences found, empty when the model agrees with the vendor sources."""
    bad = []
    table = parse_vector_table(table_text)
    names = rust_names(vectors_rs)
    for num, name, _ in table:
        want = names[num] if num < len(names) else "?"
        if name == "RSV":
            want_name = "RSV7"
            if want != want_name:
                bad.append(f"vector {num}: reserved in the table, model {want}")
        elif name != want:
            bad.append(f"vector {num}: table {name}, model {want}")
    if len(table) != len(names):
        bad.append(f"{len(table)} vectors in the table, {len(names)} in the model")
    pushes = sorted(num for num, _, irq in table if irq)
    if pushes != sorted(rust_pushes(interrupts_rs)):
        bad.append(
            f"status-stack pushes: table {pushes}, model {sorted(rust_pushes(interrupts_rs))}"
        )
    bits = parse_header_bits(header_text)
    for num, name, _ in table:
        if name in ("RSV", "RSTI") and name == "RSV":
            continue
        if name in bits and rust_slot(num) != bits[name]:
            bad.append(f"{name}: header {bits[name]}, model {rust_slot(num)}")
        elif name not in bits and name != "RSV":
            bad.append(f"{name}: not found in the header")
    return bad


def parse_215_table(text: str) -> dict[int, str]:
    """Vector number (the `// 0xNN` offset / 4) -> name of the ADSP-2157x table entries.

    Entries that exist only for other SC5xx parts (`#if __ADSP2156x__` ...) are taken as the
    plain `__ADSP215xx__` build sees them: the `RESERVED_INTERRUPT` branch.
    """
    out = {}
    for line in text.splitlines():
        m = re.match(r"\s*(INT|INT_SEC|INT_JUMP)\((\w+)[,)].*?//\s*0x([0-9a-fA-F]+)", line)
        if m:
            out[int(m.group(3), 16) // 4] = m.group(2)
    return out


def parse_215_ids(text: str) -> dict[str, int]:
    """Name -> vector (id byte 3) of the `__ADSP215xx__` block of `ADI_CID_*` defines."""
    block = text.split("#elif defined(__ADSP215xx__)", 1)[1].split("#else", 1)[0]
    return {
        m.group(1): int(m.group(2), 16)
        for m in re.finditer(r"#define\s+ADI_CID_(\w+)\s+0x([0-9A-Fa-f]{2})[0-9A-Fa-f]{6}", block)
    }


def rust_names_215(src: str) -> list[str]:
    body = re.search(r"const NAMES_215: \[&str; VECTOR_COUNT_215\] = \[(.*?)\];", src, re.S).group(
        1
    )
    return re.findall(r'"(\w*)"', body)


def check_215(table_text: str, header_text: str, vectors_rs: str) -> list[str]:
    """Differences between the 2157x model names and the vendor table and ids."""
    bad = []
    names = rust_names_215(vectors_rs)
    table = parse_215_table(table_text)
    ids = parse_215_ids(header_text)
    for num, name in table.items():
        if name not in ids:
            continue  # entry of another SC5xx part (2156x FIR/IIR, 2159x IIR0-3)
        if num != ids[name]:
            bad.append(f"{name}: table slot {num}, id {ids[name]}")
    for name, num in ids.items():
        if num >= len(names) or names[num] != name:
            bad.append(f"{name}: id {num}, model {names[num] if num < len(names) else '?'}")
    return bad


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cces", default=os.environ.get("NS4_CCES", DEFAULT_CCES))
    args = ap.parse_args(argv)
    base = Path(args.cces)
    try:
        table = (base / VECTOR_TABLE).read_text(errors="replace")
        header = (base / HEADER).read_text(errors="replace")
    except OSError as e:
        print(f"CCES sources not readable: {e}", file=sys.stderr)
        return 2
    vectors = (CORE / "vectors.rs").read_text(encoding="utf-8")
    interrupts = (CORE / "interrupts.rs").read_text(encoding="utf-8")
    bad = check(table, header, vectors, interrupts)
    n = len(parse_vector_table(table))
    try:
        t215 = (base / TABLE_215).read_text(errors="replace")
        h215 = (base / IRQ_H_215).read_text(errors="replace")
        bad += [f"2157x {b}" for b in check_215(t215, h215, vectors)]
        n += len(set(parse_215_table(t215).values()) & set(parse_215_ids(h215)))
    except OSError as e:
        print(f"2157x sources not readable: {e}", file=sys.stderr)
    for b in bad:
        print("DIFF", b)
    print(
        f"{n} vectors checked against CCES: {'OK' if not bad else str(len(bad)) + ' difference(s)'}"
    )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
