#!/usr/bin/env python3
"""Recompute the audio clock chain from the unpacked OS images, see docs/research/audio-clock.md.

    python tools/audio_clock.py arm   target/fw_unpacked/bank0_CODE.bin
    python tools/audio_clock.py pll   DSP/dsp_image_3_SY1SY2.bin DSP/dsp_image_4_SMP.bin
    python tools/audio_clock.py cgu   FX/core1_sram.bin PNO/core1_sram.bin ORG/core1_sram.bin
    python tools/audio_clock.py chain

`arm` lists the pool words of the DSP frame rate in the ARM image (reusing `dsp_frame_rate.py`),
`pll` replays the PLL block of the ADSP-2148x boot kernel (the first 0x600 bytes of the SY1SY2 and
SMP images) and prints every PMCTL write with its wait loop, `cgu` finds the stores to `CGU0_CTL`
in flat SRAM images of the ADSP-2157x chips (FX, PNO, ORG) and `chain` prints the derived numbers
next to the assumed ones. Only derived numbers are printed or stored, never firmware bytes (D20,
D128). Every rule that decodes a firmware word is strict: an unknown word raises `ValueError`.
"""

from __future__ import annotations

import argparse
import struct
import sys
from dataclasses import dataclass, field
from pathlib import Path

import dsp_frame_rate as d

#: Bytes of the ADSP-214xx SPI-slave boot kernel at the start of the SY1SY2 and SMP images.
KERNEL_BYTES = 0x600
#: Bytes of one 48-bit ISA word (least significant parcel first in the image).
ISA_WORD_BYTES = 6
#: `DM` address of `PMCTL` on the ADSP-2148x (ADSP-214xx HRM, `PMCTL` at `DM(0x2000)`).
PMCTL = 0x2000
#: Address of `CGU0_CTL` on the ADSP-2157x (CCES header name `REG_CGU0_CTL`).
CGU0_CTL = 0x3108D000

# Instruction words of the PLL block, top 16 bits and the low 32 bits (VERIFIED against the
# `sharc-run`/`isadis` listing of the kernel, docs/research/audio-clock.md section 3).
_LOAD_USTAT3 = 0x107E  # USTAT3 = DM(addr)
_STORE_USTAT3 = 0x117E  # DM(addr) = USTAT3
_BIT_CLR_USTAT3 = 0x142E  # BIT CLR USTAT3 imm32
_BIT_SET_USTAT3 = 0x140E  # BIT SET USTAT3 imm32
_DO_LCNTR_TOP = 0x0C  # DO (PC, 1) UNTIL LCE, LCNTR = n: bits 47:40 = 0x0C, n in bits 39:24
_NOP = 0

# ADSP-2148x PLL limits of the 400 MHz grade (public datasheet Rev. B, March 2013, Table 20).
VCO_MAX_HZ = 800e6
CCLK_MAX_HZ = 400e6
#: Divider values PLLD = 2, 4, 8 or 16 for ADSP-2147x/2148x; PLLD = 2 at reset (datasheet).
PLLD_VALUES = (2, 4, 8, 16)
#: Nominal master clock the ARM was written for: the float literal is `MASTER / 1024`.
ARM_MASTER_HZ = 44_444_000.0
#: Codec ratio MCLK / fs implied by `ARM_MASTER_HZ / 1024` when MCLK is the 22.222 MHz half.
HALF_MASTER_RATIO = 512
#: `PLLM` the boot kernel programs (read from the replayed PMCTL block).
EXPECTED_PLLM = 18
#: `PLLD` the final PMCTL word selects (bits 7:6 clear, VERIFIED, `def21489.h`).
EXPECTED_PLLD = 2


#: Integer clock values a master-clock constant might take (Hz); none of them is in the ARM image.
CLOCK_INT_CANDIDATES = (
    44_444_000,
    22_222_000,
    22_222_222,
    44_444_444,
    400_000_000,
    444_444_000,
    24_576_000,
    22_579_200,
    25_000_000,
    27_000_000,
)
#: The same as float32 words (the ARM keeps `F` as a float literal).
CLOCK_FLOAT_CANDIDATES = (44.444e6, 22.222e6, 44.4444e6, 22.2222e6, 400e6, 444.444e6)
#: The one clock constant the ARM image does hold: the 24 MHz count clock of its timers (D130).
ARM_TIMER_CLOCK_HZ = 24_000_000


def word_hits(code: bytes, word: int) -> list[int]:
    """Byte offsets of the 32-bit little-endian `word` in `code` (4-byte aligned)."""
    n = len(code) // 4
    return [4 * i for i, w in enumerate(struct.unpack(f"<{n}I", code[: 4 * n])) if w == word]


def clock_constants(code: bytes) -> dict[str, list[int]]:
    """Pool offsets of every integer or float32 candidate clock value found in `code`."""
    found: dict[str, list[int]] = {}
    for v in CLOCK_INT_CANDIDATES:
        if hits := word_hits(code, v):
            found[f"int {v}"] = hits
    for f in CLOCK_FLOAT_CANDIDATES:
        word = struct.unpack("<I", struct.pack("<f", f))[0]
        if hits := word_hits(code, word):
            found[f"float {f:g}"] = hits
    return found


def isa_word(data: bytes, index: int) -> int:
    """48-bit ISA word `index` of a kernel image (least significant parcel first)."""
    lo = index * ISA_WORD_BYTES
    if lo + ISA_WORD_BYTES > len(data):
        raise ValueError(f"ISA word {index} lies outside the {len(data)} byte image")
    return int.from_bytes(data[lo : lo + ISA_WORD_BYTES], "little")


@dataclass
class PmctlProgram:
    """Replay of the PMCTL read-modify-write sequence of the boot kernel."""

    #: (value written, wait loop cycles that follow it) in program order.
    writes: list[tuple[int, int]] = field(default_factory=list)
    #: Bits any BIT CLR or BIT SET of the sequence touches (the rest keeps its reset value).
    touched: int = 0
    #: First ISA word of the block (the `USTAT3 = DM(PMCTL)` that opens it).
    first_word: int = 0

    @property
    def final(self) -> int:
        return self.writes[-1][0]

    @property
    def pllm(self) -> int:
        return self.final & 0x3F


def pmctl_program(kernel: bytes, reset: int = 0) -> PmctlProgram:
    """Replay the PLL block: from the first `USTAT3 = DM(PMCTL)` to the first foreign word.

    The block uses only five instruction forms (load, store, BIT CLR, BIT SET, DO loop with an
    immediate count and one NOP body); anything else ends it, and a block that does not store at
    least once raises `ValueError`. `reset` is the value the first read returns.
    """
    n_words = min(len(kernel), KERNEL_BYTES) // ISA_WORD_BYTES
    start = next(
        (i for i in range(n_words) if isa_word(kernel, i) == (_LOAD_USTAT3 << 32 | PMCTL)),
        None,
    )
    if start is None:
        raise ValueError("no `USTAT3 = DM(PMCTL)` in the kernel")
    prog = PmctlProgram(first_word=start)
    ustat3 = reset
    memory = reset
    i = start
    while i < n_words:
        w = isa_word(kernel, i)
        top, low = w >> 32, w & 0xFFFFFFFF
        if top == _LOAD_USTAT3 and low == PMCTL:
            ustat3 = memory
        elif top == _STORE_USTAT3 and low == PMCTL:
            memory = ustat3
            prog.writes.append((memory, 0))
        elif top == _BIT_CLR_USTAT3:
            ustat3 &= ~low & 0xFFFFFFFF
            prog.touched |= low
        elif top == _BIT_SET_USTAT3:
            ustat3 |= low
            prog.touched |= low
        elif (w >> 40) == _DO_LCNTR_TOP and (w & 0xFFFFFF) == 1:
            count = (w >> 24) & 0xFFFF
            if not prog.writes:
                raise ValueError("wait loop before the first PMCTL write")
            if isa_word(kernel, i + 1) != _NOP:
                raise ValueError(f"wait loop at word {i} has a body other than one NOP")
            value, _ = prog.writes[-1]
            prog.writes[-1] = (value, prog.writes[-1][1] + count)
            i += 1  # the NOP body
        else:
            break
        i += 1
    if not prog.writes:
        raise ValueError("the PLL block never stores to PMCTL")
    return prog


def finput_hz(clkin_hz: float, indiv: bool) -> float:
    """PLL input: CLKIN, or CLKIN / 2 with the input divider (datasheet Figure 4)."""
    return clkin_hz / 2.0 if indiv else clkin_hz


def vco_hz(finput: float, pllm: int) -> float:
    """`fVCO = 2 * PLLM * fINPUT` (datasheet, EE-290 equation 1)."""
    return 2.0 * pllm * finput


def cclk_hz(finput: float, pllm: int, plld: int = 2) -> float:
    """`fCCLK = 2 * PLLM * fINPUT / PLLD` (datasheet, EE-290 equation 3)."""
    if plld not in PLLD_VALUES:
        raise ValueError(f"PLLD must be one of {PLLD_VALUES}")
    return vco_hz(finput, pllm) / plld


def max_finput_hz(pllm: int, vco_max: float = VCO_MAX_HZ) -> float:
    """Highest PLL input that keeps the VCO inside its limit for this multiplier."""
    return vco_max / (2.0 * pllm)


def cgu_ctl_values(sram: bytes) -> list[tuple[int, int | None]]:
    """Stores to `CGU0_CTL` in a flat VISA SRAM image and the `BIT SET USTAT1` before each.

    The 6-byte store `DM(0x3108D000) = USTAT1` is searched at 2-byte alignment; the value is the
    immediate of the 6-byte `BIT SET USTAT1 imm` right before it, or `None` when that word is
    something else. ASSUMED: the store sits in code (no data word has these bytes in the images).
    """
    store = bytes([0x70, 0x11, 0x08, 0x31, 0x00, 0xD0])  # parcels 0x1170 0x3108 0xD000, LE
    out: list[tuple[int, int | None]] = []
    at = sram.find(store)
    while at != -1:
        value = None
        if at >= 6 and at % 2 == 0:
            p0, p1, p2 = (
                int.from_bytes(sram[at - 6 + 2 * k : at - 4 + 2 * k], "little") for k in range(3)
            )
            if p0 == 0x1400:  # BIT SET USTAT1 imm32
                value = p1 << 16 | p2
        out.append((at, value))
        at = sram.find(store, at + 2)
    return out


def msel(ctl: int) -> int:
    """`MSEL` of a `CGU0_CTL` word (bits 14:8, ASSUMED layout of the ADSP-2157x HRM)."""
    return (ctl >> 8) & 0x7F


@dataclass(frozen=True)
class Chain:
    """Derived numbers of the audio clock chain, all from `ARM_MASTER_HZ` and the replayed PLL."""

    frame_rate: float
    master_half: float
    cclk_2148x: float
    vco_2148x: float
    #: CCLK cycles of one audio frame (`cclk_2148x / frame_rate`).
    cclk_over_f: float
    #: Frame rate that an exact 400 MHz CCLK would give at 9,216 cycles per frame.
    ideal_frame_rate: float
    #: `ideal_frame_rate` over `frame_rate` minus one, in ppm.
    ppm_vs_ideal: float


def chain(pllm: int = EXPECTED_PLLM, plld: int = EXPECTED_PLLD) -> Chain:
    """Frame rate, 22.222 MHz half master and the 2148x PLL numbers they imply."""
    frame_rate = ARM_MASTER_HZ / 1024
    half = frame_rate * HALF_MASTER_RATIO
    # INDIV = 0 (VERIFIED: def21489.h PMCTL bits, kernel's last write), so fINPUT = CLKIN = half
    fin = half
    cclk = cclk_hz(fin, pllm, plld)
    ideal = CCLK_MAX_HZ / 9216
    return Chain(
        frame_rate=frame_rate,
        master_half=half,
        cclk_2148x=cclk,
        vco_2148x=vco_hz(fin, pllm),
        cclk_over_f=cclk / frame_rate,
        ideal_frame_rate=ideal,
        ppm_vs_ideal=(ideal / frame_rate - 1.0) * 1e6,
    )


def _cmd_arm(args: argparse.Namespace) -> int:
    code = Path(args.code).read_bytes()
    hits = [(off, name) for off, name in d.find_literals(code) if name == "fs"]
    for off, _ in hits:
        print(f"fs {d.FS!r} Hz float literal at pool 0x{d.LOAD_BASE + off:08x}")
    print(f"{len(hits)} pool word(s) of fs; MASTER / 1024 = {ARM_MASTER_HZ:.0f} / 1024")
    for off in word_hits(code, ARM_TIMER_CLOCK_HZ):
        print(f"timer clock {ARM_TIMER_CLOCK_HZ} Hz at pool 0x{d.LOAD_BASE + off:08x}")
    other = clock_constants(code)
    print(f"other clock constants: {other if other else 'none'}")
    return 0 if hits else 1


def _cmd_pll(args: argparse.Namespace) -> int:
    kernels = [Path(p).read_bytes()[:KERNEL_BYTES] for p in args.images]
    if any(k != kernels[0] for k in kernels):
        print("boot kernels differ between the images")
        return 1
    prog = pmctl_program(kernels[0])
    start = 0x8C000 + prog.first_word
    print(f"kernels: {len(kernels)} image(s), identical; PLL block starts at ISA word 0x{start:x}")
    for k, (value, wait) in enumerate(prog.writes):
        print(f"  write {k}: PMCTL = 0x{value:x}, then {wait} wait cycles")
    print(f"final 0x{prog.final:x}: PLLM = {prog.pllm}, touched bits 0x{prog.touched:x}")
    ok = prog.pllm == EXPECTED_PLLM
    print(f"PLLM = {EXPECTED_PLLM}: {'yes' if ok else 'NO'}")
    return 0 if ok else 1


def _cmd_cgu(args: argparse.Namespace) -> int:
    status = 0
    for p in args.images:
        found = cgu_ctl_values(Path(p).read_bytes())
        for at, value in found:
            text = "not a BIT SET" if value is None else f"0x{value:x} (MSEL = {msel(value)})"
            print(f"{p}: CGU0_CTL store at byte 0x{at:x}, value {text}")
        if not found:
            status = 1
    return status


def _cmd_chain(_: argparse.Namespace) -> int:
    c = chain()
    print(f"frame rate F            {c.frame_rate:.5f} Hz (ARM literal, MASTER / 1024)")
    print(f"half master (512 F)     {c.master_half:.1f} Hz")
    vco, cclk = c.vco_2148x / 1e6, c.cclk_2148x / 1e6
    print(f"2148x VCO / CCLK        {vco:.4f} / {cclk:.4f} MHz (PLLM {EXPECTED_PLLM}, PLLD 2)")
    limits = (VCO_MAX_HZ / 1e6, CCLK_MAX_HZ / 1e6)
    print(f"2148x limit             VCO <= {limits[0]:.0f} MHz, CCLK <= {limits[1]:.0f} MHz")
    print(f"CCLK / F                {c.cclk_over_f:.4f} cycles per frame")
    print(f"400 MHz / 9216 vs F     {c.ideal_frame_rate:.5f} Hz, {c.ppm_vs_ideal:+.2f} ppm")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("arm")
    p.add_argument("code")
    p.set_defaults(fn=_cmd_arm)
    p = sub.add_parser("pll")
    p.add_argument("images", nargs="+")
    p.set_defaults(fn=_cmd_pll)
    p = sub.add_parser("cgu")
    p.add_argument("images", nargs="+")
    p.set_defaults(fn=_cmd_cgu)
    p = sub.add_parser("chain")
    p.set_defaults(fn=_cmd_chain)
    args = ap.parse_args(argv)
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
