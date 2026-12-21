#!/usr/bin/env python3
"""Verify the OQ36 PNO -> FX (and ORG) Master Clock 2D SPORT DMA transfer.

Reads local, untrusted DSP LDR images (never committed) and prints only
descriptor addresses, 2D DMA geometry, and mapped DM word offsets — never
firmware bytes or disassembly.

Usage:
    uv run python -I tools/oq36_pno_fx_transfer.py \\
        --pno <dsp_image_1_PNO.bin> \\
        --fx <dsp_image_0_FX.bin> \\
        [--org <dsp_image_2_ORG.bin>] \\
        [--pno-core1 <core1_sram.bin>]
"""

from __future__ import annotations

import argparse
import struct
import sys
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ns4_dsp_ldr  # noqa: E402

# VERIFIED: ADSP-2157x global L1 byte-address map (docs/research/lle-fx-stage-install.md,
# docs/research/pump-dsp-source.md). Core 1 base 0x28000000, core 2 base 0x28800000; core-relative
# DM word offset = (byte_addr - core_base) // 4 (matching `byte_to_core_dm`); MP alias word addr =
# byte_addr // 4.
CORE1_BASE = 0x2800_0000
CORE2_BASE = 0x2880_0000
CORE_SPAN = 0x0080_0000
# EMPIRICAL: FX, PNO, and ORG LDR images place their SPORT DMA descriptor tables in the single L2
# data block starting at 0x20004000 (332 to 844 B; `tools/ns4_dsp_ldr.py` output on
# `dsp_image_{0_FX,1_PNO,2_ORG}.bin`). The upper bound 0x20010000 is an ASSUMED scan window below
# the zero-fill L2 buffers (0x20010000 in FX, 0x20008000 in PNO).
L2_DESC_MIN = 0x2000_0000
L2_DESC_MAX = 0x2001_0000
# VERIFIED: LDR data block tag low 16 bits (`tools/ns4_dsp_ldr.py`, checked on all 24 core sections
# of v1.66 FX, PNO, and ORG; docs/research/dsp-image-hunt.md 5.17).
L2_DATA_KIND = ns4_dsp_ldr.DATA

# VERIFIED: PNO core 1 pointer table DM(0xB0159..0xB015E) (docs/research/pno-full-pass.md,
# docs/research/pump-clock-writer.md, live trace of core1_sram.bin via sharc-live --pno).
PNO_PTR_BASE = 0xB0159
PNO_PTR_COUNT = 6
PNO_CLOCK_PTR_DMS = (0xB015A, 0xB015C, 0xB015E)

# VERIFIED: FX core 1 strip base and clock offset (docs/research/pump-dsp-source.md s2).
FX_STRIP_BASES = (0xC01BC, 0xB003C)
FX_CLOCK_STRIP_OFFSET = 0x74


@dataclass(frozen=True)
class DmaDesc:
    """One 7-word ADSP-2157x 2D SPORT DMA descriptor in L2 memory."""

    at: int
    next_ptr: int
    addr: int
    cfg: int
    xcnt: int
    xmod: int
    ycnt: int
    ymod: int

    def signed_xmod(self) -> int:
        return self.xmod - (1 << 32) if self.xmod >= (1 << 31) else self.xmod

    def signed_ymod(self) -> int:
        return self.ymod - (1 << 32) if self.ymod >= (1 << 31) else self.ymod

    def element_addr(self, x: int, y: int) -> int:
        """Byte address accessed at 2D position `(x, y)` (0-indexed)."""
        if not (0 <= x < self.xcnt and 0 <= y < self.ycnt):
            raise ValueError(f"({x}, {y}) out of bounds for xcnt={self.xcnt}, ycnt={self.ycnt}")
        sxm = self.signed_xmod()
        sym = self.signed_ymod()
        row_step = (self.xcnt - 1) * sxm + sym
        return (self.addr + y * row_step + x * sxm) & 0xFFFF_FFFF

    def locate_byte(self, byte_addr: int) -> tuple[int, int] | None:
        """Return `(x, y)` if `byte_addr` falls within this 2D descriptor, else `None`."""
        for y in range(self.ycnt):
            for x in range(self.xcnt):
                if self.element_addr(x, y) == byte_addr:
                    return (x, y)
        return None


def byte_to_core_dm(byte_addr: int) -> tuple[int, int]:
    """Convert an ADSP-2157x L1 system byte address to `(core, dm_word)`."""
    if CORE1_BASE <= byte_addr < CORE1_BASE + CORE_SPAN:
        return (1, (byte_addr - CORE1_BASE) // 4)
    if CORE2_BASE <= byte_addr < CORE2_BASE + CORE_SPAN:
        return (2, (byte_addr - CORE2_BASE) // 4)
    raise ValueError(f"address {byte_addr:#x} is outside core 1/2 L1 windows")


def mp_alias_to_byte(mp_word: int) -> int:
    """Convert a SHARC+ multiprocessor word alias (`0x0A2xxxxx`) to a byte address."""
    return (mp_word * 4) & 0xFFFF_FFFF


def parse_l2_descriptors(data: bytes, base_addr: int = 0x2000_4000) -> list[DmaDesc]:
    """Extract 2D SPORT DMA descriptors from an L2 descriptor block."""
    n = len(data) // 4
    words = struct.unpack(f"<{n}I", data[: n * 4])
    descs: list[DmaDesc] = []
    i = 0
    while i + 7 <= len(words):
        nxt, addr, cfg, xc, xm, yc, ym = words[i : i + 7]
        if (
            L2_DESC_MIN <= nxt < L2_DESC_MAX
            and CORE1_BASE <= addr < CORE2_BASE + CORE_SPAN
            and 1 <= xc <= 16
            and 2 <= yc <= 256
        ):
            descs.append(
                DmaDesc(
                    at=base_addr + i * 4,
                    next_ptr=nxt,
                    addr=addr,
                    cfg=cfg,
                    xcnt=xc,
                    xmod=xm,
                    ycnt=yc,
                    ymod=ym,
                )
            )
            i += 7
        else:
            i += 1
    return descs


def _block_payload(raw: bytes, block: ns4_dsp_ldr.Block) -> bytes:
    """Return the payload bytes of an LDR data block, skipping its 16-byte header."""
    start = block.offset + ns4_dsp_ldr.HEADER
    return raw[start : start + block.count]


def load_l2_descriptors(ldr_path: Path) -> list[DmaDesc]:
    """Read 2D L2 DMA descriptors from a local DSP `.bin` LDR image."""
    raw = ldr_path.read_bytes()
    blocks, _ = ns4_dsp_ldr.parse_blocks(raw)
    out: list[DmaDesc] = []
    for b in blocks:
        if L2_DESC_MIN <= b.address < L2_DESC_MAX and b.kind == L2_DATA_KIND:
            payload = _block_payload(raw, b)
            out.extend(parse_l2_descriptors(payload, b.address))
    return out


def load_linear_descriptors(ldr_path: Path) -> list[tuple[int, int, int, int]]:
    """Extract linear `(at, addr, cfg, xcnt)` descriptors with `addr` in core 1/2 L1."""
    raw = ldr_path.read_bytes()
    blocks, _ = ns4_dsp_ldr.parse_blocks(raw)
    out: list[tuple[int, int, int, int]] = []
    for b in blocks:
        if L2_DESC_MIN <= b.address < L2_DESC_MAX and b.kind == L2_DATA_KIND:
            payload = _block_payload(raw, b)
            words = struct.unpack(f"<{len(payload) // 4}I", payload[: (len(payload) // 4) * 4])
            for i in range(len(words) - 3):
                nxt, addr, cfg, xc = words[i : i + 4]
                if (
                    L2_DESC_MIN <= nxt < L2_DESC_MAX
                    and CORE1_BASE <= addr < CORE2_BASE + CORE_SPAN
                    and 1 <= xc <= 128
                ):
                    out.append((b.address + i * 4, addr, cfg, xc))
    return out


def trace_mp_alias(
    mp_word: int,
    pno_tx_2d: list[DmaDesc],
    fx_rx_2d: list[DmaDesc],
    pno_tx_lin: list[tuple[int, int, int, int]],
    org_rx_lin: list[tuple[int, int, int, int]],
) -> list[str]:
    """Trace one PNO core 1 MP alias word to FX 2D RX and ORG linear RX targets."""
    byte_addr = mp_alias_to_byte(mp_word)
    core, dm = byte_to_core_dm(byte_addr)
    lines = [f"  mp=0x{mp_word:08x} -> byte=0x{byte_addr:08x} (PNO c{core} DM(0x{dm:05x}))"]
    for idx, tx in enumerate(pno_tx_2d):
        pos = tx.locate_byte(byte_addr)
        if pos is None:
            continue
        x, y = pos
        lines.append(f"    PNO TX 2D @{tx.at:#x} (half {idx}): x={x} y={y}")
        if idx < len(fx_rx_2d):
            rx = fx_rx_2d[idx]
            dst = rx.element_addr(x, y)
            rc, rdm = byte_to_core_dm(dst)
            lines.append(
                f"    FX  RX 2D @{rx.at:#x} (half {idx}): x={x} y={y} -> "
                f"byte=0x{dst:08x} (FX c{rc} DM(0x{rdm:05x}))"
            )
    for at, addr, _cfg, xc in pno_tx_lin:
        if addr <= byte_addr < addr + xc * 4 and (byte_addr - addr) % 4 == 0:
            off = (byte_addr - addr) // 4
            lines.append(f"    PNO TX lin @{at:#x} (x={xc}): word={off} (0x{off:x})")
            for oat, oaddr, _ocfg, oxc in org_rx_lin:
                if oxc == xc and (oaddr & 0xFFFF) == (addr & 0xFFFF):
                    oc, odm = byte_to_core_dm(oaddr + off * 4)
                    lines.append(
                        f"    ORG RX lin @{oat:#x} (x={oxc}): word={off} -> "
                        f"ORG c{oc} DM(0x{odm:05x})"
                    )
    return lines


def read_pno_ptrs(core1_sram: bytes) -> dict[int, int]:
    """Read `DM(0xB0159..0xB015E)` from a flat PNO core 1 SRAM dump."""
    return {
        PNO_PTR_BASE + i: struct.unpack_from("<I", core1_sram, (PNO_PTR_BASE + i) * 4)[0]
        for i in range(PNO_PTR_COUNT)
    }


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--pno", type=Path, required=True, help="Path to dsp_image_1_PNO.bin")
    ap.add_argument("--fx", type=Path, required=True, help="Path to dsp_image_0_FX.bin")
    ap.add_argument("--org", type=Path, help="Optional path to dsp_image_2_ORG.bin")
    ap.add_argument("--pno-core1", type=Path, help="Optional flat target/PNO/core1_sram.bin")
    args = ap.parse_args(argv)

    pno_2d = load_l2_descriptors(args.pno)
    fx_2d = [d for d in load_l2_descriptors(args.fx) if d.addr in (0x2830_0830, 0x282C_0230)]
    pno_lin = [d for d in load_linear_descriptors(args.pno) if d[3] == 20]
    org_lin = [d for d in load_linear_descriptors(args.org) if d[3] == 20] if args.org else []

    print(f"PNO 2D TX descriptors: {len(pno_2d)}")
    for d in pno_2d:
        print(
            f"  @{d.at:#x} addr={d.addr:#x} cfg={d.cfg:#x} "
            f"x={d.xcnt} xmod={d.signed_xmod():#x} y={d.ycnt} ymod={d.signed_ymod():#x}"
        )
    print(f"FX 2D RX descriptors (block 2): {len(fx_2d)}")
    for d in fx_2d:
        print(
            f"  @{d.at:#x} addr={d.addr:#x} cfg={d.cfg:#x} "
            f"x={d.xcnt} xmod={d.signed_xmod():#x} y={d.ycnt} ymod={d.signed_ymod():#x}"
        )
    offsets = [
        f"{b:#x}+{FX_CLOCK_STRIP_OFFSET:#x}={b + FX_CLOCK_STRIP_OFFSET:#x}" for b in FX_STRIP_BASES
    ]
    print(f"FX strip clock offsets: {offsets}")

    if args.pno_core1:
        ptrs = read_pno_ptrs(args.pno_core1.read_bytes())
        print("PNO core 1 DM(0xB0159..0xB015E) initial values:")
        for dm in sorted(ptrs):
            print(f"  DM(0x{dm:05x}) = 0x{ptrs[dm]:08x}")
        print("Clock writer MP alias trace (I4=B015A, I5=B015C, I6=B015E, both ping-pong halves):")
        for dm in PNO_CLOCK_PTR_DMS:
            base_mp = ptrs[dm]
            print(f"DM(0x{dm:05x}):")
            for half_mp in (base_mp, base_mp + 0x10000):
                for line in trace_mp_alias(half_mp, pno_2d, fx_2d, pno_lin, org_lin):
                    print(line)
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
