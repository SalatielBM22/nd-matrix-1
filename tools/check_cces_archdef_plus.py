#!/usr/bin/env python3
"""Checks the ADSP-2157x memory map, SHARC+ core registers and register bits against CCES ArchDef.

    python tools/check_cces_archdef_plus.py [--cces DIR] [--root DIR]

Companion of `tools/check_cces_archdef.py` (PR 797 era: 21489 windows, universal register codes
and IOP addresses). This one covers what that left out: the ADSP-21571 map, the bit positions of
the status registers, the SHARC+ ASTAT/STKY bits, the system register addresses of the model and
the field positions of the SPI boot, EP DMA and SRU registers.

Reads `System/ArchDef/` of the local CCES install (never copied into the repository, D20):
`ADSP-21571-memory.xml`, the core register files `ADSP-214xx-core.xml` (21489) and
`ADSP-215xx-core.xml` (SHARC+, 21571), the 21571 system register list `ADSP-21571-registers.xml`,
the 21489 IOP list `ADSP-2148x-extended.xml`, and the Rust sources of the model. One line per
check: `ok`, `info`
(a fact that is not a disagreement) or `DIFF` (exit 1 on any DIFF). Only symbol names, addresses
and small integers are printed; no vendor text. The headers, SRU and DMA blocks are covered by
`tools/check_cces_blocks.py` and `tools/sru_table.py`.
"""

import argparse
import re
import sys
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
ARCHDEF = "System/ArchDef"
SRC = "crates/nord-sharc/src"
FILES = {
    "memory": f"{SRC}/core/memory.rs",
    "core": f"{SRC}/core/mod.rs",
    "sysregs": f"{SRC}/core/sysregs.rs",
    "stacks": f"{SRC}/core/stacks.rs",
    "interrupts": f"{SRC}/core/interrupts.rs",
    "timer": f"{SRC}/core/timer.rs",
    "sdram": f"{SRC}/core/sdram.rs",
    "l2": f"{SRC}/core/periph/l2.rs",
    "ringdma": f"{SRC}/core/periph/ringdma.rs",
    "spi_boot": f"{SRC}/core/periph/spi_boot.rs",
    "epchain": f"{SRC}/core/periph/epchain.rs",
    "sru": f"{SRC}/core/periph/sru_table.rs",
}
# Rust files whose `0x30xx_xxxx`/`0x31xx_xxxx` literals are system register addresses.
MMR_FILES = (
    [f"{SRC}/core/periph/{n}.rs" for n in ("sc57x", "sec", "spi2", "dma", "glue", "ringdma")]
    + [f"{SRC}/{n}.rs" for n in ("harness", "audio_clock")]
    + [f"{SRC}/runner/{n}.rs" for n in ("live_presets", "fx_run", "pass")]
)
# Rust files whose `0x28xx_xxxx` literals are SHARC L1 byte aliases.
ALIAS_FILES = [f"{SRC}/runner/live_presets.rs", f"{SRC}/runner/fx_run.rs"]
# Register blocks whose model constant is the block base, not a register.
BLOCK_BASES = {0x3104_4000: "SPI2_"}
# Model constants of stack status, interrupt, timer and mode bits:
# (file key, constant, parent register, XML field name).
BIT_CONSTS = [
    ("stacks", "PCFL", "STKYX", "PCFL"),
    ("stacks", "PCEM", "STKYX", "PCEM"),
    ("stacks", "SSOV", "STKYX", "SSOV"),
    ("stacks", "SSEM", "STKYX", "SSEM"),
    ("stacks", "LSOV", "STKYX", "LSOV"),
    ("stacks", "LSEM", "STKYX", "LSEM"),
    ("interrupts", "NESTM", "MODE1", "NESTM"),
    ("interrupts", "IRPTEN", "MODE1", "IRPTEN"),
    ("timer", "TIMEN", "MODE2", "TIMEN"),
    ("sysregs", "MMASK_RESET", "MODE1", "PEYEN"),
    ("core", "MODE1_PEYEN", "MODE1", "PEYEN"),
]
# SRU field positions on which two CCES sources disagree: (register, (bit, width)) -> reason. The
# model follows `ADSP-21489-sru.xml` crossed with `def21489.h`/`sru21489.h` (`tools/sru_table.py`).
SRU_SOURCES_DISAGREE = {
    ("SRU_CLK4", (10, 5)): "ArchDef lists SPDIF_EXTPLLCLK_I here, the generator sources do not",
    ("SRU_FS3", (25, 5)): "ArchDef lists SPDIF_RX_I here, the generator sources do not",
    (
        "SRU_DAT5",
        (24, 6),
    ): "model has DIR_I (HRM SRU_DAT5 table lists DIR_I (29-24)), ArchDef omits it",
}
# Model constants of the SPI boot DMA control register: (constant, XML name of the SPIDMAC field).
SPIDMAC_BITS = [("DEN", "SPIDEN"), ("RCV", "SPIRCV"), ("INTEN", "INTEN"), ("DMAS", "SPIDMAS")]


def num(text: str) -> int:
    return int(text.replace("_", ""), 0)


def attrs(tag: str) -> dict[str, str]:
    return dict(re.findall(r'([\w-]+)="([^"]*)"', tag))


def tags(text: str, name: str) -> list[dict[str, str]]:
    return [attrs(m) for m in re.findall(rf"<{name}\s+([^>]*?)/?>", text)]


def parse_segments(text: str) -> list[dict]:
    """`<memory-segment>` of a 21571 map: core, start, end, width in bits, name."""
    return [
        {
            "core": a.get("core", ""),
            "start": num(a["start"]),
            "end": num(a["end"]),
            "width": num(a["width"]),
            "name": a["name"],
        }
        for a in tags(text, "memory-segment")
        if "core" in a
    ]


def parse_alias_sets(text: str) -> list[list[dict]]:
    """`<alias-set>` of a 21489 map: a list of `{start, end, width}` ranges per set."""
    out = []
    for body in re.findall(r"<alias-set>(.*?)</alias-set>", text, re.S):
        out.append(
            [
                {"start": num(a["start"]), "end": num(a["end"]), "width": int(a["width"])}
                for a in tags(body, "range")
            ]
        )
    return out


def parse_core_regs(text: str) -> tuple[dict[str, int], dict[tuple[str, str], tuple[int, int]]]:
    """Universal register codes (`index`) and `(parent, field)` -> `(bit, width)` of a core file."""
    codes: dict[str, int] = {}
    fields: dict[tuple[str, str], tuple[int, int]] = {}
    for a in tags(text, "register"):
        if "parent" in a:
            name = a["name"].split(".")[-1]
            fields[(a["parent"], name)] = (int(a["bit-position"]), int(a["bit-size"]))
        elif "index" in a and a.get("type") == "REG_TYPE_UNIV":
            codes[a["name"]] = num(a["index"])
    return codes, fields


def parse_core_widths(text: str) -> dict[str, int]:
    return {a["name"]: int(a["bit-size"]) for a in tags(text, "register") if "group" in a}


def parse_addresses(text: str) -> dict[int, str]:
    """Register address -> name of a registers file (`read-address`)."""
    return {
        num(a["read-address"]): a["name"] for a in tags(text, "register") if "read-address" in a
    }


def parse_iop_fields(text: str) -> dict[str, tuple[int, dict[str, tuple[int, int]]]]:
    """IOP register -> (address, field -> (bit, width)) of the 21489 extended file."""
    regs: dict[str, tuple[int, dict]] = {}
    for a in tags(text, "register"):
        if "read-address" in a:
            regs[a["name"]] = (num(a["read-address"]), {})
    for a in tags(text, "register"):
        if a.get("parent") in regs and "bit-position" in a:
            regs[a["parent"]][1][a["name"]] = (int(a["bit-position"]), int(a["bit-size"]))
    return regs


def rust_const(text: str, name: str) -> int:
    """`const NAME: ty = N;` or `1 << N;` of the Rust source (plain numbers and shifts only)."""
    m = re.search(rf"const\s+{name}\s*:\s*\w+\s*=\s*([^;]+);", text)
    if not m:
        raise ValueError(f"constant {name} not found")
    v = m.group(1).strip()
    s = re.fullmatch(r"1\s*<<\s*(\d+)", v)
    return 1 << int(s.group(1)) if s else num(v)


def rust_range(text: str, name: str) -> tuple[int, int]:
    """`const NAME: Range<u32> = A..B;` -> `(A, B)`."""
    m = re.search(rf"const\s+{name}\s*:[^=]*=\s*(0x[0-9A-Fa-f_]+)\s*\.\.\s*(0x[0-9A-Fa-f_]+)", text)
    if not m:
        raise ValueError(f"range {name} not found")
    return num(m.group(1)), num(m.group(2))


def rust_expr(expr: str) -> int:
    """`A | B << C | D` of plain numbers and shifts."""
    v = 0
    for term in expr.split("|"):
        m = re.fullmatch(r"\s*([0-9A-Fa-fx_]+)\s*(?:<<\s*(\d+))?\s*", term)
        v |= num(m.group(1)) << int(m.group(2) or 0)
    return v


def rust_masks(text: str) -> dict:
    """Stored-bit masks of the SHARC+ ASTAT/STKY registers in `sysregs.rs`."""
    astat = re.search(r"const ASTAT_EXTRA_PLUS: u32 = ([^;]+);", text).group(1)
    stky = re.search(r"STKY_WRITABLE_PLUS: \[u32; 2\] = \[([^\]]+)\];", text).group(1)
    return {"astat_extra": rust_expr(astat), "stky": [rust_expr(p) for p in stky.split(",")]}


def rust_sru(text: str) -> list[tuple[str, int, list[tuple[str, int, int]]]]:
    """`(register, address, [(field, lo, hi)])` of the generated SRU table."""
    out = []
    for m in re.finditer(
        r'RegDef \{ name: "(\w+)", addr: (0x[0-9a-fA-F]+),.*?fields: &\[(.*?)\] \}', text, re.S
    ):
        fl = [
            (n, int(lo), int(hi))
            for n, lo, hi in re.findall(r'name: "(\w+)", lo: (\d+), hi: (\d+)', m.group(3))
        ]
        out.append((m.group(1), num(m.group(2)), fl))
    return out


def bits(mask: int) -> list[int]:
    return [i for i in range(32) if mask >> i & 1]


class Report:
    def __init__(self) -> None:
        self.rows: list[tuple[str, str]] = []

    def eq(self, what: str, got, want) -> None:
        fmt = (lambda v: f"{v:#x}") if isinstance(got, int) and isinstance(want, int) else str
        self.rows.append(
            ("ok" if got == want else "DIFF", f"{what}: model {fmt(got)} xml {fmt(want)}")
        )

    def ok(self, cond: bool, what: str) -> None:
        self.rows.append(("ok" if cond else "DIFF", what))

    def info(self, what: str) -> None:
        self.rows.append(("info", what))

    @property
    def diffs(self) -> int:
        return sum(1 for s, _ in self.rows if s == "DIFF")


def check_21571_map(r: Report, segs: list[dict], m: dict) -> None:
    """L1, L2, alias and system windows of the 21571 map; the P1 and P2 lists must agree."""
    p1 = [s for s in segs if s["core"] == "P1"]
    p2 = [s for s in segs if s["core"] == "P2"]
    key = lambda s: (s["start"], s["end"], s["width"], s["name"].replace("MP ", ""))  # noqa: E731
    r.eq("21571 segments of core P1 and P2", len(p1), len(p2))
    r.ok(
        sorted(map(key, p1)) == sorted(map(key, p2)), "21571 P1 and P2 segment lists are identical"
    )

    def seg(name: str) -> dict:
        return next(s for s in p1 if s["name"] == name)

    bw, nw = seg("L2 RAM 8-bit (BW)"), seg("L2 RAM 32-bit (NW)")
    r.eq("L2 base (l2::BASE)", m["l2_base"], bw["start"])
    r.eq("L2 bytes (l2::BYTES)", m["l2_bytes"], bw["end"] + 1 - bw["start"])
    r.eq("L2 NW window base (sdram::BASE)", m["sdram_base"], nw["start"])
    r.eq("L2 NW window words (sdram::WORDS)", m["sdram_words"], nw["end"] + 1 - nw["start"])
    r.eq("L2 loader base (sdram::LOADER_BASE)", m["sdram_loader"], bw["start"])
    r.eq("L2 NW bytes = BW bytes", 4 * (nw["end"] + 1 - nw["start"]), bw["end"] + 1 - bw["start"])
    mmr = seg("SHARC Core MMRs 32-bit (NW)")
    r.eq("21571 core MMR window words (IOP_WORDS)", m["iop_words"], mmr["end"] + 1 - mmr["start"])
    nw_blocks = [seg(f"L1 32-bit (NW) Block {i}") for i in range(4)]
    lo, hi = m["sram"]
    r.ok(
        all(lo <= b["start"] and b["end"] < hi for b in nw_blocks),
        f"21571 L1 normal-word blocks inside SRAM_WORDS {lo:#x}..{hi:#x}",
    )
    words = sum(b["end"] + 1 - b["start"] for b in nw_blocks)
    r.info(f"21571 populated L1 normal words {words:#x} of the model's flat {hi - lo:#x}")
    # BW alias of core k: 0x28000000 + 0x800000 k + 4 x normal-word address;
    # MP NW alias: 0x0A000000 + 0x200000 k + address.
    for k, core in enumerate(("SHARC0", "SHARC1")):
        for i, b in enumerate(nw_blocks):
            bwb = seg(f"MP {core} L1 8-bit (BW) Block {i}")
            r.eq(
                f"{core} block {i} BW alias = 0x28000000 + {k:#x}*0x800000 + 4*NW",
                bwb["start"],
                0x2800_0000 + 0x80_0000 * k + 4 * b["start"],
            )
            r.eq(
                f"{core} block {i} BW alias size = 4 x NW size",
                bwb["end"] + 1 - bwb["start"],
                4 * (b["end"] + 1 - b["start"]),
            )
            mp = seg(f"MP {core} L1 32-bit (NW) Block {i}")
            r.eq(
                f"{core} block {i} MP NW alias = 0x0A000000 + {k:#x}*0x200000 + NW",
                mp["start"],
                0x0A00_0000 + 0x20_0000 * k + b["start"],
            )
    mp0 = seg("MP SHARC0 L1 32-bit (NW) Block 0")
    r.eq(
        "MP NW alias base (ringdma::DMA_BASE)", m["dma_base"], mp0["start"] - nw_blocks[0]["start"]
    )
    for a in m["aliases"]:
        hit = [
            s["name"]
            for s in p1
            if s["width"] == 8 and s["start"] <= a <= s["end"] and "MP" in s["name"]
        ]
        r.ok(bool(hit), f"model L1 alias {a:#x} lies in {hit[0] if hit else 'no MP BW segment'}")
    sysbw = seg("System MMRs 8-bit (BW)")
    for a, name in sorted(m["mmr"].items()):
        r.ok(
            sysbw["start"] <= a <= sysbw["end"],
            f"model system address {a:#x} ({name}) inside the system MMR window",
        )


def check_core_regs(
    r: Report, fields214: dict, fields215: dict, model: dict, widths215: dict
) -> None:
    """Universal register codes, bit positions and SHARC+ differences of the core registers."""
    for key, const, parent, field in BIT_CONSTS:
        v = model["bits"][const]
        for tag, f in (("21489", fields214), ("SHARC+", fields215)):
            bit = f[(parent, field)][0]
            r.eq(f"{const} = {parent}.{field} ({tag})", v, 1 << bit)
    r.eq(
        "SPIHI_VECTOR = IRPTL_P1I bit (21489)", model["spihi"], fields214[("IRPTL", "IRPTL_P1I")][0]
    )
    # SHARC+ ASTAT and STKY: every bit the model stores must be a defined field.
    for reg, stored in (
        ("ASTATX", model["masks"]["astat_extra"] | 0x3F | 7 << 11 | 1 << 18),
        ("ASTATY", model["masks"]["astat_extra"] | 0x3F | 7 << 11 | 1 << 18),
    ):
        defined = {b for (p, _), (b, w) in fields215.items() if p == reg for b in range(b, b + w)}
        extra = [b for b in bits(stored) if b not in defined]
        r.ok(not extra, f"SHARC+ {reg} stored bits all defined (undefined stored: {extra})")
        gone = [b for b in sorted(defined) if b not in bits(stored)]
        r.info(f"SHARC+ {reg} defined but not stored (simulator write/read-back): {gone}")
    for y, reg in enumerate(("STKYX", "STKYY")):
        defined = {b for (p, _), (b, w) in fields215.items() if p == reg for b in range(b, b + w)}
        stored = model["masks"]["stky"][y]
        extra = [b for b in bits(stored) if b not in defined]
        r.ok(not extra, f"SHARC+ {reg} writable bits all defined (undefined writable: {extra})")
    d214 = {b for (p, _), (b, w) in fields214.items() if p == "STKYX" for b in range(b, b + w)}
    over = [b for b in bits(0xF81F_FFFF) if b not in d214]
    r.info(
        f"21489 STKY writable bits the XML leaves undefined (simulator stores them, census): {over}"
    )
    r.eq("SHARC+ PCSTK width bits (ISINT bit 25, ISCALL bit 24)", widths215.get("PCSTK"), 26)
    r.info("SHARC+ MODE1 adds SELPE/SINEST/IPERREN/DPERREN/SPERREN (bits 31..27) and drops CSEL")
    r.info("SHARC+ MODE2 has SNEN bit 0 and SLOWLOOP bit 7 but no IRQ0E/IRQ1E/IRQ2E")


def check_iop(r: Report, iop: dict, model: dict) -> None:
    """IOP register addresses and bit fields of the 21489 (SPI-slave boot, EP chain DMA, SRU)."""
    for name in ("IISPI", "IMSPI", "CSPI", "CPSPI", "SPIDMAC"):
        r.eq(f"{name} address", model["spi"][name], iop[name][0])
    r.eq("DMAC0 address", model["epchain"]["DMAC0"], iop["DMAC0"][0])
    r.eq("CPEP0 address", model["epchain"]["CPEP0"], iop["CPEP0"][0])
    r.eq("DMAC0 DEN bit", model["epchain"]["DEN"], 1 << iop["DMAC0"][1]["DMAC0_DEN"][0])
    for const, field in SPIDMAC_BITS:
        r.eq(f"SPIDMAC {const} = {field}", model["spi"][const], 1 << iop["SPIDMAC"][1][field][0])
    for name, addr, fl in model["sru"]:
        if name not in iop:
            r.ok(False, f"SRU register {name} missing from the XML")
            continue
        r.eq(f"{name} address", addr, iop[name][0])
        want = set(iop[name][1].values())
        have = {(lo, hi - lo + 1) for _, lo, hi in fl}
        for fname, lo, hi in fl:
            pos = (lo, hi - lo + 1)
            if pos in want:
                r.ok(True, f"{name}.{fname} bits {lo}..{hi} equal an XML field")
            elif (name, pos) in SRU_SOURCES_DISAGREE:
                r.info(f"{name}.{fname} bits {lo}..{hi}: {SRU_SOURCES_DISAGREE[(name, pos)]}")
            elif fname.startswith("INV_"):
                r.info(f"{name}.{fname} bit {lo} (invert flag) is not listed in the XML")
            else:
                r.ok(False, f"{name}.{fname} bits {lo}..{hi}: no XML field there")
        missing = sorted(p for p in want - have if (name, p) not in SRU_SOURCES_DISAGREE)
        for p in sorted(want - have):
            if (name, p) in SRU_SOURCES_DISAGREE:
                r.info(f"{name} XML field at {p}: {SRU_SOURCES_DISAGREE[(name, p)]}")
        r.ok(not missing, f"{name}: every XML field position is a model field (missing {missing})")


def check_mmr(r: Report, addrs: dict[int, str], used: dict[int, str]) -> None:
    for a in sorted(used):
        if a in addrs:
            r.ok(True, f"model address {a:#x} is {addrs[a]} ({used[a]})")
        elif a in BLOCK_BASES:
            fam = [x for x, n in addrs.items() if n.startswith(BLOCK_BASES[a])]
            r.ok(
                bool(fam) and a <= min(fam) < a + 0x100,
                f"model address {a:#x} is the base of {BLOCK_BASES[a]}* ({used[a]})",
            )
        else:
            r.ok(False, f"model address {a:#x} ({used[a]}) is not a register of the XML")


def code_of(path: Path) -> str:
    """Rust source without its test module and without comments."""
    text = path.read_text(encoding="utf-8").split("#[cfg(test)]")[0]
    return re.sub(r"//[^\n]*", "", text)


def parse_model(root: Path) -> dict:
    t = {k: (root / v).read_text(encoding="utf-8") for k, v in FILES.items()}
    mmr: dict[int, str] = {}
    for f in MMR_FILES:
        text = code_of(root / f)
        for m in re.finditer(r"\b0x(3[01][0-9A-Fa-f]{2})_?([0-9A-Fa-f]{4})\b", text):
            mmr.setdefault(int(m.group(1) + m.group(2), 16), Path(f).name)
    aliases = set()
    for f in ALIAS_FILES:
        text = code_of(root / f)
        for m in re.finditer(r"\b0x(28[0-9A-Fa-f]{2})_?([0-9A-Fa-f]{4})\b", text):
            aliases.add(int(m.group(1) + m.group(2), 16))
    return {
        "iop_words": rust_const(t["core"], "IOP_WORDS"),
        "sram": rust_range(t["memory"], "SRAM_WORDS"),
        "l2_base": rust_const(t["l2"], "BASE"),
        "l2_bytes": rust_const(t["l2"], "BYTES"),
        "sdram_base": rust_const(t["sdram"], "BASE"),
        "sdram_words": rust_const(t["sdram"], "WORDS"),
        "sdram_loader": rust_const(t["sdram"], "LOADER_BASE"),
        "dma_base": rust_const(t["ringdma"], "DMA_BASE"),
        "mmr": mmr,
        "aliases": sorted(aliases),
        "masks": rust_masks(t["sysregs"]),
        "bits": {c: rust_const(t[k], c) for k, c, _, _ in BIT_CONSTS},
        "spihi": rust_const(t["spi_boot"], "SPIHI_VECTOR"),
        "spi": {
            n: rust_const(t["spi_boot"], n)
            for n in ("IISPI", "IMSPI", "CSPI", "CPSPI", "SPIDMAC", "DEN", "RCV", "INTEN", "DMAS")
        },
        "epchain": {n: rust_const(t["epchain"], n) for n in ("DMAC0", "CPEP0", "DEN")},
        "sru": rust_sru(t["sru"]),
    }


def run(cces: Path, root: Path) -> Report:
    ad = cces / ARCHDEF
    rd = lambda n: (ad / n).read_text(encoding="utf-8", errors="replace")  # noqa: E731
    model = parse_model(root)
    r = Report()
    check_21571_map(r, parse_segments(rd("ADSP-21571-memory.xml")), model)
    core214, core215 = rd("ADSP-214xx-core.xml"), rd("ADSP-215xx-core.xml")
    _, f214 = parse_core_regs(core214)
    _, f215 = parse_core_regs(core215)
    check_core_regs(r, f214, f215, model, parse_core_widths(core215))
    check_iop(r, parse_iop_fields(rd("ADSP-2148x-extended.xml")), model)
    check_mmr(r, parse_addresses(rd("ADSP-21571-registers.xml")), model["mmr"])
    return r


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cces", default=DEFAULT_CCES)
    ap.add_argument("--root", default=str(Path(__file__).resolve().parents[1]))
    args = ap.parse_args()
    if not (Path(args.cces) / ARCHDEF / "ADSP-21571-memory.xml").exists():
        print(f"CCES not installed at {args.cces}: nothing to check")
        return 0
    r = run(Path(args.cces), Path(args.root))
    for status, line in r.rows:
        print(f"{status:4} {line}")
    n = sum(1 for s, _ in r.rows if s == "ok")
    print(f"{n} ok, {r.diffs} DIFF, {len(r.rows) - n - r.diffs} info")
    return 1 if r.diffs else 0


if __name__ == "__main__":
    sys.exit(main())
