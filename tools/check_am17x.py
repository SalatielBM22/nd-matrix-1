#!/usr/bin/env python3
"""Check the AM17x addresses and bit numbers of the LLE ARM harness against TI's public manuals.

The constants are read from the Rust sources and compared with the value looked up in the text of

* AM1705 data sheet SPRS657F, https://www.ti.com/lit/ds/symlink/am1705.pdf
* AM1707 (AM17x family) Technical Reference Manual SPRUH94D, https://www.ti.com/lit/pdf/SPRUH94

Both PDFs are downloaded by the user into `.reference/ti/` (git-ignored, never committed) as
`am1705.pdf` and `spruh94.pdf`; `pdftotext` (poppler) is needed. Exits 0 with `SKIPPED` when a PDF
or `pdftotext` is missing, 1 on a mismatch. The check covers the manuals, not the board: that the
host is an AM1705 is the photo identification of `docs/research/mainboard-photo-analysis.md`.

    python tools/check_am17x.py [--dir .reference/ti]
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import re
import shutil
import subprocess
from dataclasses import dataclass, replace
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SHA256 = {
    "am1705.pdf": "f2c16110300e04aaf3271a17616f3881dc70ee4cfb88a5a89c0601fd6ba4fe6b",
    "spruh94.pdf": "63616b98f9f159988373a0a8c4c856675e62f0562adcf59c5aec4c55c2d31f63",
}
DS, TRM = "am1705.pdf", "spruh94.pdf"
REGS = "crates/nord-arm/src/machine/regs.rs"
I2C = "crates/nord-arm/src/machine/i2c.rs"
BOOT = "crates/nord-arm/src/machine/boot.rs"
SYSBUS = "crates/nord-arm/src/machine/sysbus.rs"
UART = "crates/nord-arm/src/machine/uart.rs"
# an address as the data sheet prints it: `0x01C1 4000`
HEX = r"0x[0-9A-F]{4} [0-9A-F]{4}"
CAPTURE = r"0x(?P<hi>[0-9A-F]{4}) (?P<lo>[0-9A-F]{4})"


@dataclass(frozen=True)
class Row:
    """One fact. `value` is `match` (the address the pattern captured, minus `base`) or a
    constant the pattern's presence proves; `const` is the Rust item it must equal."""

    name: str
    doc: str
    pattern: str
    file: str = ""
    const: str = ""
    base: int = 0
    value: int | None = None
    expect: int | None = None


def _map(name: str, label: str, file: str, const: str, start: int | None = None) -> Row:
    pat = rf"{CAPTURE}\s+{HEX}\s+\d+[KM]?\s+{label}"
    return Row(name, DS, pat, file, const, expect=start)


def _reg(name: str, acronym: str, file: str, const: str, base: int, inst: int = 0) -> Row:
    """A register table line with `inst + 1` instance columns; instance `inst` is the one used."""
    pat = rf"{HEX}\s+" * inst + rf"{CAPTURE}\s+(?:{HEX}\s+)*{acronym}\b"
    return Row(name, DS, pat, file, const, base=base)


def _bit(name: str, pattern: str, value: int, file: str = "", const: str = "") -> Row:
    return Row(name, TRM, pattern, file, const, value=value)


ROWS: tuple[Row, ...] = (
    _map("PSC0 base", "PSC 0", REGS, "PSC0_BASE"),
    _map("PSC1 base", "PSC 1", REGS, "PSC1_BASE"),
    _map("SYSCFG base", "SYSCFG", REGS, "SYSCFG0_BASE"),
    _map("GPIO base", "GPIO", SYSBUS, "GPIO_BASE"),
    _map("I2C0 base", "I2C 0", I2C, "I2C_BASE"),
    _map("UART2 base", "UART 2", UART, "UART2_BASE"),
    _map("McASP1 control (the 0x01D04000 block)", "McASP 1 Control", "", "", 0x01D0_4000),
    _map("SPI1 base", "SPI 1", "", "", 0x01E1_2000),
    _map("USB0 base", "USB0", "", "", 0x01E0_0000),
    _map("on-chip RAM (SRAM_BASE)", "On-chip RAM", BOOT, "SRAM_BASE"),
    _map("EMIFB SDRAM (LOAD_BASE)", "EMIFB SDRAM Data", BOOT, "LOAD_BASE"),
    _map("ARM local RAM (vector page)", "ARM local RAM", BOOT, "HIGH_PAGE"),
    Row("MDSTAT offset", DS, rf"{CAPTURE}-\s+{HEX}-\s+MDSTAT0", REGS,
        "MDSTAT", base=0x01C1_0000),
    Row("MDCTL offset", DS, rf"{CAPTURE}-\s+{HEX}-\s+MDCTL0", REGS,
        "MDCTL", base=0x01C1_0000),
    Row("GPIO bank-pair stride", DS, rf"{CAPTURE}\s+DIR23\b", SYSBUS, "GPIO_BANK_STRIDE",
        base=0x01E2_6010),
    _reg("CFGCHIP2", "CFGCHIP2", REGS, "CFGCHIP2", 0),
    _reg("SPI1 SPIBUF", "SPIBUF", REGS, "SPI1_SPIBUF", 0, inst=1),
    _reg("USB0 CTRLR", "CTRLR", REGS, "USB0_CTRLR", 0),
    _reg("I2C ICSTR", "ICSTR", I2C, "I2C_STR", 0x01C2_2000),
    _reg("I2C ICCNT", "ICCNT", I2C, "I2C_CNT", 0x01C2_2000),
    _reg("I2C ICDRR", "ICDRR", I2C, "I2C_DRR", 0x01C2_2000),
    _reg("I2C ICSAR", "ICSAR", I2C, "I2C_SAR", 0x01C2_2000),
    _reg("I2C ICDXR", "ICDXR", I2C, "I2C_DXR", 0x01C2_2000),
    _reg("I2C ICMDR", "ICMDR", I2C, "I2C_MDR", 0x01C2_2000),
    _reg("I2C ICPDIN", "ICPDIN", I2C, "I2C_PDIN", 0x01C2_2000),
    _reg("UART IIR", "IIR", UART, "IIR", 0x01D0_D000, inst=2),
    _reg("UART LSR", "LSR", UART, "LSR", 0x01D0_D000, inst=2),
    _bit("CFGCHIP2 USB0PHYCLKGD is bit 17", r"\n\s+17\s+USB0PHYCLKGD\b", 1 << 17, REGS,
         "PHYCLKGD"),
    _bit("USB0 CTRLR RESET is bit 0", r"\n\s+0\s+RESET\s+Soft reset", 1, REGS, "USB0_RESET"),
    _bit("ICPDIN bits 0 SCL and 1 SDA", r"\n\s+1\s+PDIN1[\s\S]{0,200}?SDA[\s\S]{0,600}?"
         r"\n\s+0\s+PDIN0[\s\S]{0,200}?SCL", 3, REGS, "PDIN_IDLE"),
    Row("UART2 input clock is PLL0_SYSCLK2", DS, r"UART\(s\) input clock source is PLL0_SYSCLK2",
        value=0),
    Row("PSC0 module 13 is the PRUSS", DS, r"\n13\s+PRUSS\s+AlwaysON", value=0),
    Row("456 MHz speed grade is suffix 4", DS, r"4 = 456 MHz", value=0),
    Row("SYSCLK2 to ARM is a fixed 1:2", TRM, r"SYSCLK2\s+Yes\s+1:2", value=0),
    Row("Timers run from AUXCLK, the PLL bypass clock", TRM,
        r"AUXCLK\s+McASP serial clock, Timers", value=0),
    Row("CFGCHIP2 USB0REF_FREQ 2h is 24 MHz", TRM, r"2h\s+24 MHz", value=0),
    Row("McASP PDIN bit 26 is the ACLKX pin", TRM, r"\n\s+26\s+ACLKX\s+Logic level on ACLKX",
        value=0),
    *(
        _bit(f"{reg} bit {bit} is {field}", rf"\n\s+{bit}\s+{field}\s+{words}", 1 << bit, I2C, c)
        for reg, bit, field, words, c in (
            ("ICSTR", 1, "NACK", "No-acknowledgment interrupt flag", "STR_NACK"),
            ("ICSTR", 2, "ARDY", "Register-access-ready interrupt flag", "STR_ARDY"),
            ("ICSTR", 3, "ICRRDY", "Receive-data-ready interrupt flag", "STR_RRDY"),
            ("ICSTR", 4, "ICXRDY", "Transmit-data-ready interrupt flag", "STR_XRDY"),
            ("ICSTR", 12, "BB", "Bus busy bit", "STR_BB"),
            ("ICMDR", 9, "TRX", "Transmitter mode bit", "MDR_TRX"),
            ("ICMDR", 10, "MST", "Master mode bit", "MDR_MST"),
            ("ICMDR", 11, "STP", "STOP condition bit", "MDR_STP"),
            ("ICMDR", 13, "STT", "START condition bit", "MDR_STT"),
        )
    ),
)  # fmt: skip


def rust_consts(text: str) -> dict[str, int]:
    """Every `const NAME: T = expr;` whose expression is built from integers, `+` and `<<`."""
    exprs = dict(re.findall(r"\bconst (\w+): \w+ = ([^;\[\]{}]+);", text))
    out: dict[str, int] = {}

    def value(node: ast.AST) -> int:
        if isinstance(node, ast.Constant) and isinstance(node.value, int):
            return node.value
        if isinstance(node, ast.Name):
            return resolve(node.id)
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
            return value(node.left) + value(node.right)
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.LShift):
            return value(node.left) << value(node.right)
        raise ValueError("unsupported expression")

    def resolve(name: str) -> int:
        if name not in out:
            out[name] = value(ast.parse(exprs[name].strip(), mode="eval").body)
        return out[name]

    for name in exprs:
        try:
            resolve(name)
        except (ValueError, KeyError, SyntaxError):
            continue
    return out


def py_consts(text: str) -> dict[str, int]:
    """Module-level integer constants of a Python file, tuple assignments included."""
    out: dict[str, int] = {}
    for node in ast.parse(text).body:
        if not isinstance(node, ast.Assign) or len(node.targets) != 1:
            continue
        target, value = node.targets[0], node.value
        tup = isinstance(target, ast.Tuple) and isinstance(value, ast.Tuple)
        pairs = zip(target.elts, value.elts) if tup else [(target, value)]
        for t, v in pairs:
            if isinstance(t, ast.Name) and isinstance(v, ast.Constant) and type(v.value) is int:
                out[t.id] = v.value
    return out


def source_consts(path: Path) -> dict[str, int]:
    text = path.read_text(encoding="utf-8")
    return py_consts(text) if path.suffix == ".py" else rust_consts(text)


# the Python harness carries its own copies of the I2C and GPIO numbers
_PY = {I2C: "tools/arm_i2c.py", SYSBUS: "tools/arm_boot.py"}
ROWS += tuple(
    replace(r, name=f"{r.name} ({_PY[r.file]})", file=_PY[r.file])
    for r in ROWS
    if r.file in _PY and r.const != "I2C_PDIN"
)


def check(row: Row, text: str, consts: dict[str, int]) -> str | None:
    """`None` when the manual and the source agree, else what differs."""
    found = re.search(row.pattern, text)
    if not found:
        return "not found in the manual"
    if row.value is not None:
        manual = row.value
    else:
        manual = int(found["hi"] + found["lo"], 16) - row.base
    if row.expect is not None and manual != row.expect:
        return f"manual says {manual:#x}, expected {row.expect:#x}"
    if not row.const:
        return None
    have = consts.get(row.const)
    if have is None:
        return f"{row.const} not found in {row.file}"
    return None if have == manual else f"manual {manual:#x}, source {have:#x}"


def pdf_text(path: Path) -> str:
    p = subprocess.run(["pdftotext", "-layout", str(path), "-"], capture_output=True, check=True)
    return p.stdout.decode("utf-8", "replace")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dir", type=Path, default=ROOT / ".reference/ti")
    a = ap.parse_args(argv)
    missing = [n for n in SHA256 if not (a.dir / n).is_file()]
    if missing or not shutil.which("pdftotext"):
        print(f"SKIPPED: need pdftotext and {', '.join(missing) or 'the PDFs'} in {a.dir}")
        return 0
    text = {}
    for name, want in SHA256.items():
        got = hashlib.sha256((a.dir / name).read_bytes()).hexdigest()
        if got != want:
            print(f"note: {name} sha256 {got} differs from the revision read for the audit")
        text[name] = pdf_text(a.dir / name)
    sources = {r.file for r in ROWS if r.file}
    consts = {f: source_consts(ROOT / f) for f in sources}
    bad = 0
    for row in ROWS:
        why = check(row, text[row.doc], consts.get(row.file, {}))
        bad += why is not None
        print(f"{'FAIL' if why else 'ok  '} {row.name}" + (f": {why}" if why else ""))
    print(f"{len(ROWS) - bad}/{len(ROWS)} rows agree")
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
