#!/usr/bin/env python3
"""Checks the CGU, RCU, TRU, LP1, SPORT-DMA and L2 constants of the model against CCES.

    python tools/check_cces_blocks.py [--cces DIR] [--root DIR]

Reads `SHARC/include/sys/ADSP_21571.h`, `ADSP_21571_device.h` and `SHARC/ldf/ADSP-21571.ldf` of the
local CCES install (never copied into the repository, D20) and the Rust sources of the model
(`sc57x.rs`, `l2.rs`, `live_presets.rs`, `audio_clock.rs`). One line per check: `ok` or `DIFF`
(exit 1 on any DIFF). Only symbol names, addresses and small integers are printed; no vendor text.
Extends PR #750 (`docs/research/periph-header-check.md`: SEC, SPI2, DMA) to the other blocks.
"""

import argparse
import re
import sys
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
REG_H = "SHARC/include/sys/ADSP_21571.h"
DEV_H = "SHARC/include/sys/ADSP_21571_device.h"
LDF = "SHARC/ldf/ADSP-21571.ldf"
PERIPH = "crates/nord-sharc/src/core/periph"
FILES = {
    "sc57x": f"{PERIPH}/sc57x.rs",
    "l2": f"{PERIPH}/l2.rs",
    "presets": "crates/nord-sharc/src/runner/live_presets.rs",
    "clock": "crates/nord-sharc/src/audio_clock.rs",
}
# Channel order of `Sc57x::new`: DMA0..7 are SPORT0 A, 0 B, 1 A, 1 B, ... 3 B.
SPORT_CHANNELS = [(p, h) for p in range(4) for h in "AB"]
# `CGU0_DIV` last written by the firmware (`docs/research/audio-clock.md` section 4).
FW_CGU_DIV = 0x4241
FW_CGU_CTL = 0x1400


def num(text: str) -> int:
    return int(text.replace("_", ""), 0)


def parse_defines(text: str) -> dict[str, int]:
    """`#define NAME value` (plain number) and `BITM_*` masks of `_ADI_MSK_3(value, ...)`."""
    out: dict[str, int] = {}
    for m in re.finditer(
        r"^#define\s+(\w+)\s+\(?(?:_ADI_MSK_3\()?(0x[0-9A-Fa-f]+|\d+)", text, re.M
    ):
        out.setdefault(m.group(1), num(m.group(2)))
    return out


def parse_irqs(text: str) -> dict[str, int]:
    """`NAME_IRQn = (ADI_INTR_BASE + n)` source ids, as `NAME_IRQn: n`."""
    return {
        m.group(1): int(m.group(2))
        for m in re.finditer(r"(\w+_IRQn)\s*=\s*\(\s*ADI_INTR_BASE\s*\+\s*(\d+)\s*\)", text)
    }


def parse_ldf_l2(text: str) -> list[tuple[int, int]]:
    """`(start, end)` of every `mem_L2*` memory segment of the linker description."""
    return [
        (num(m.group(1)), num(m.group(2)))
        for m in re.finditer(
            r"mem_L2\w*\s*\{[^}]*?START\((0x[0-9A-Fa-f]+)\)\s*END\((0x[0-9A-Fa-f]+)\)", text
        )
    ]


def parse_model(files: dict[str, str]) -> dict:
    """Constants of the Rust model, read from its source text."""
    sc, l2 = files["sc57x"], files["l2"]

    def const(text: str, name: str) -> int:
        m = re.search(rf"const\s+{name}\s*:\s*\w+\s*=\s*([0-9A-Fa-fx_]+)\s*;", text)
        if not m:
            raise ValueError(f"constant {name} not found")
        return num(m.group(1))

    sec = re.search(r"const SPORT_SEC:\s*\[u32;\s*8\]\s*=\s*\[([^\]]*)\]", sc)
    sport = re.search(
        r"base:\s*(0x[0-9A-Fa-f_]+)\s*\+\s*(0x[0-9A-Fa-f]+)\s*\*\s*n.*?master:\s*(\d+)\s*\+\s*n"
        r".*?slave:\s*(\d+)\s*\+\s*n",
        sc,
        re.S,
    )
    if not (sec and sport):
        raise ValueError("SPORT slot table not found in sc57x.rs")
    extra = [
        (num(a), k, int(m), int(s), int(i))
        for a, k, m, s, i in re.findall(
            r"\((0x[0-9A-Fa-f_]+),\s*Kind::(\w+),\s*(\d+),\s*(\d+),\s*(\d+)\)", sc
        )
    ]
    devs: dict[int, set[int]] = {}
    for a, v in re.findall(
        r"\((0x3108_?[0-9A-Fa-f_]+),\s*(0x[0-9A-Fa-f]+|\d+)\)", files["presets"]
    ):
        devs.setdefault(num(a), set()).add(num(v))
    return {
        "tru_base": const(sc, "TRU_BASE"),
        "lp1_base": const(sc, "LP1_BASE"),
        "sport_sec": [int(x) for x in sec.group(1).split(",") if x.strip()],
        "sport_base": num(sport.group(1)),
        "sport_stride": num(sport.group(2)),
        "sport_master0": int(sport.group(3)),
        "sport_slave0": int(sport.group(4)),
        "extra": extra,
        "tru_words": int(re.search(r"tru:\s*vec!\[0;\s*(\d+)\]", sc).group(1)),
        "tru_window": num(
            re.search(r"TRU_BASE\)\s*<\s*(0x[0-9A-Fa-f]+)\s*\{\s*self\.tru", sc).group(1)
        ),
        "l2_base": const(l2, "BASE"),
        "l2_bytes": num(re.search(r"pub const BYTES: usize = ([0-9A-Fa-fx_]+)", l2).group(1)),
        "devs": devs,
        "msel": const(files["clock"], "CGU_MSEL_2157X"),
    }


def check(
    hdr: dict[str, int], irq: dict[str, int], l2_segs: list, model: dict
) -> list[tuple[bool, str]]:
    """`(ok, line)` for every comparison of the model with the header."""
    rows: list[tuple[bool, str]] = []

    def eq(what: str, got, want) -> None:
        rows.append(
            (
                got == want,
                f"{what}: model {got:#x} header {want:#x}"
                if isinstance(got, int) and isinstance(want, int)
                else f"{what}: model {got} header {want}",
            )
        )

    def field(reg: str, name: str, value: int) -> int:
        return (value & hdr[f"BITM_{reg}_{name}"]) >> hdr[f"BITP_{reg}_{name}"]

    # TRU
    eq("TRU0 base (ADI_TRU0_BASE)", model["tru_base"], hdr["ADI_TRU0_BASE"])
    eq("TRU0_SSR0 address", hdr["REG_TRU0_SSR0"], hdr["ADI_TRU0_BASE"])
    last = max(int(k[len("REG_TRU0_SSR") :]) for k in hdr if re.fullmatch(r"REG_TRU0_SSR\d+", k))
    eq(
        "TRU0 SSR stride (last SSR at +4n)",
        hdr[f"REG_TRU0_SSR{last}"] - hdr["REG_TRU0_SSR0"],
        4 * last,
    )
    rows.append(
        (
            model["tru_words"] > last,
            f"TRU slave select words stored: {model['tru_words']} > last SSR {last}",
        )
    )
    rows.append(
        (
            model["tru_window"] > 4 * last,
            f"TRU stored window {model['tru_window']:#x} covers SSR{last}",
        )
    )
    rows.append(
        (
            hdr["REG_TRU0_MTR"] - hdr["ADI_TRU0_BASE"] >= model["tru_window"],
            "TRU0_MTR and TRU0_GCTL lie outside the stored SSR window (generic store)",
        )
    )
    # LP1
    eq("LP1 base (ADI_LP1_BASE)", model["lp1_base"], hdr["ADI_LP1_BASE"])
    # SPORT DMA channels 0..7
    eq("SPORT DMA stride", model["sport_stride"], hdr["ADI_DMA1_BASE"] - hdr["ADI_DMA0_BASE"])
    eq("SPORT DMA0 base", model["sport_base"], hdr["ADI_DMA0_BASE"])
    for n, (p, h) in enumerate(SPORT_CHANNELS):
        tag = f"SPORT{p}_{h}_DMA"
        eq(f"DMA{n} base", model["sport_base"] + model["sport_stride"] * n, hdr[f"ADI_DMA{n}_BASE"])
        eq(f"{tag} TRU master", model["sport_master0"] + n, hdr[f"TRGM_{tag}"])
        eq(f"{tag} TRU slave", model["sport_slave0"] + n, hdr[f"TRGS_{tag}"])
        eq(f"{tag} SEC id", model["sport_sec"][n], irq[f"{tag}_IRQn"])
    # SPI2 and LP1 DMA channels
    want = {
        "Spi2Tx": ("ADI_DMA26_BASE", "TRGM_SPI2_TXDMA", "TRGS_SPI2_TXDMA", "SPI2_TXDMA_IRQn"),
        "Spi2Rx": ("ADI_DMA27_BASE", "TRGM_SPI2_RXDMA", "TRGS_SPI2_RXDMA", "SPI2_RXDMA_IRQn"),
        "Lp1": ("ADI_DMA36_BASE", "TRGM_LP1_DMA", "TRGS_LP1_DMA", "LP1_DMA_IRQn"),
    }
    for base, kind, master, slave, sec in model["extra"]:
        b, m, s, i = want[kind]
        eq(f"{kind} DMA base", base, hdr[b])
        eq(f"{kind} TRU master", master, hdr[m])
        eq(f"{kind} TRU slave", slave, hdr[s])
        eq(f"{kind} SEC id", sec, irq[i])
    # CGU
    eq("CGU0_CTL address (ADI_CGU0_BASE)", hdr["REG_CGU0_CTL"], hdr["ADI_CGU0_BASE"])
    eq(
        "CGU0_CTL.MSEL of the firmware value 0x1400 (field [14:8])",
        field("CGU_CTL", "MSEL", FW_CGU_CTL),
        model["msel"],
    )
    eq("CGU0_CTL.DF of 0x1400", field("CGU_CTL", "DF", FW_CGU_CTL), 0)
    eq(
        "CGU0_CTL MSEL field width (mask)",
        hdr["BITM_CGU_CTL_MSEL"],
        0x7F << hdr["BITP_CGU_CTL_MSEL"],
    )
    for name, want_v in (
        ("CSEL", 1),
        ("S0SEL", 2),
        ("SYSSEL", 2),
        ("S1SEL", 2),
        ("DSEL", 0),
        ("OSEL", 0),
    ):
        eq(
            f"CGU0_DIV.{name} of the firmware value 0x4241",
            field("CGU_DIV", name, FW_CGU_DIV),
            want_v,
        ) if False else eq(
            f"CGU0_DIV.{name} of the firmware value 0x4241",
            field("CGU_DIV", name, FW_CGU_DIV),
            want_v,
        )
    eq(
        "CGU0_DIV.UPDT|ALGN|LOCK of 0x4241 clear",
        FW_CGU_DIV
        & (hdr["BITM_CGU_DIV_UPDT"] | hdr["BITM_CGU_DIV_ALGN"] | hdr["BITM_CGU_DIV_LOCK"]),
        0,
    )
    cgu_stat = (1 << hdr["BITP_CGU_STAT_PLLEN"]) | (1 << hdr["BITP_CGU_STAT_PLOCK"])
    for reg, name, val in (
        (hdr["REG_CGU0_STAT"], "CGU0_STAT preset = PLLEN | PLOCK", cgu_stat),
        (hdr["REG_RCU0_MSG"], "RCU0_MSG preset = C2IDLE", 1 << hdr["BITP_RCU_MSG_C2IDLE"]),
        (hdr["REG_RCU0_CRSTAT"], "RCU0_CRSTAT preset = CR2", 1 << hdr["BITP_RCU_CRSTAT_CR2"]),
    ):
        got = model["devs"].get(reg)
        rows.append(
            (
                got == {val},
                f"{name} at {reg:#x}: model {sorted(got) if got else None} header {val:#x}",
            )
        )
    eq(
        "RCU0_CRCTL.CR2 bit equals CRSTAT.CR2",
        hdr["BITP_RCU_CRCTL_CR2"],
        hdr["BITP_RCU_CRSTAT_CR2"],
    )
    # L2
    segs = sorted(l2_segs)
    contiguous = all(a[1] + 1 == b[0] for a, b in zip(segs, segs[1:]))
    eq("L2 base (first ldf segment)", model["l2_base"], segs[0][0])
    eq("L2 size (ldf segments, contiguous)", model["l2_bytes"], segs[-1][1] + 1 - segs[0][0])
    rows.append((contiguous, "L2 ldf segments are contiguous"))
    return rows


def load(cces: Path, root: Path) -> tuple:
    def rd(p: Path) -> str:
        return p.read_text(encoding="utf-8", errors="replace")

    hdr = parse_defines(rd(cces / REG_H)) | parse_defines(rd(cces / DEV_H))
    irq = parse_irqs(rd(cces / DEV_H))
    return (
        hdr,
        irq,
        parse_ldf_l2(rd(cces / LDF)),
        parse_model({k: rd(root / v) for k, v in FILES.items()}),
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--cces", default=DEFAULT_CCES)
    ap.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
    args = ap.parse_args()
    cces = Path(args.cces)
    if not (cces / REG_H).exists():
        print(f"{cces / REG_H} not found: CCES not installed, nothing to check", file=sys.stderr)
        return 0
    rows = check(*load(cces, Path(args.root)))
    for ok, line in rows:
        print(("ok   " if ok else "DIFF ") + line)
    bad = sum(not ok for ok, _ in rows)
    print(f"{len(rows)} checks, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
