#!/usr/bin/env python3
"""Reproducible verification checks for OQ21 (biquad/gain tables) and OQ36 (PNO static scan).

Reads local, untrusted firmware images (never committed) and prints only addresses, dimensions,
ratios, errors, and hit counts — never firmware bytes or disassembly.

Usage:
    uv run python -I tools/oq21_oq36_check.py <v166_bank0_CODE.bin> \\
        [--v168 <v168_bank0_CODE.bin>] [--pno-dir <target/PNO>]
"""

from __future__ import annotations

import argparse
import math
import struct
from pathlib import Path

# VERIFIED: OS v1.66 ARM0 load base (docs/research/arm-dsp-protocol.md; pools hold 0xC0xxxxxx).
LOAD_BASE = 0xC000_0000

# VERIFIED: bank0_CODE.bin@0x2F730C (OS v1.66), checked by `tools/oq21_oq36_check.py` + v1.68 exact
# 9,216 B match at 0x2F76AC (+0x3A0); 3 groups x 6 rows x 128 f32 = 9,216 B, 512 B/row, all finite,
# bounded by row -1 (-2.739971..28.0) and row 18 (0.1..10.0).
BIQUAD_OFFSET_V166 = 0x2F730C
BIQUAD_GROUPS = 3
BIQUAD_ROWS_PER_GROUP = 6
BIQUAD_COLS = 128
BIQUAD_SIZE_BYTES = BIQUAD_GROUPS * BIQUAD_ROWS_PER_GROUP * BIQUAD_COLS * 4  # 9,216 bytes
BIQUAD_ROW_BYTES = BIQUAD_COLS * 4  # 512 bytes

# VERIFIED: bank0_CODE.bin@0x2AE5B4 (OS v1.66), checked by `tools/oq21_oq36_check.py` + v1.68 exact
# 76 B match at 0x2AE91C (+0x368); 19 f32 matching 10^((i-12)/20), max abs error 9.238e-07.
STAGE_GAIN_OFFSET_V166 = 0x2AE5B4
STAGE_GAIN_LEN = 19
STAGE_GAIN_SIZE_BYTES = STAGE_GAIN_LEN * 4  # 76 bytes

# VERIFIED: PNO/FX DM word & system byte addresses scanned statically for OQ36
# (docs/research/pump-clock-writer.md, docs/research/pump-dsp-source.md); checked by
# `tools/oq21_oq36_check.py --pno-dir target/PNO`.
DEFAULT_PNO_TARGETS = (
    0xB03F9,
    0x282C0FE4,
    0xB0164,
    0x282C0590,
    0xC0230,
    0x283008C0,
    0x28300830,
    0x283008D0,
)

# VERIFIED: OQ21 v1.66 ARM literal-pool targets (row bases, gain table, sender 0xC01BE108);
# checked by `tools/oq21_oq36_check.py` (1 hit each for 0xC02F730C and 0xC01BE108, 0 for the rest).
DEFAULT_LITERAL_TARGETS = (
    0xC02F730C,
    0xC02F750C,
    0xC02F770C,
    0xC02F7F0C,
    0xC02F8B0C,
    0xC02AE5B4,
    0xC01BE108,
)

# VERIFIED: row order A, B, A', B', C, C' within each 6-row group (docs/research/fx-eq-words.md s5;
# matches the 6 stack slots [sp+0x1C, 0x20, 0x18, 0x14, 0x10, 0x0C] in 0xC01BE108).
ROW_NAMES = ("A", "B", "A'", "B'", "C", "C'")


def find_literal_refs(code: bytes, target: int, load_base: int = LOAD_BASE) -> list[int]:
    """Return every virtual address where the little-endian u32 `target` appears in `code`."""
    pat = struct.pack("<I", target)
    hits: list[int] = []
    pos = 0
    while True:
        idx = code.find(pat, pos)
        if idx == -1:
            break
        hits.append(load_base + idx)
        pos = idx + 4
    return hits


def check_biquad_table(code: bytes, offset: int = BIQUAD_OFFSET_V166) -> dict[str, object]:
    """Inspect the 3x6x128 little-endian f32 table at `offset` and its immediate neighbours."""
    end = offset + BIQUAD_SIZE_BYTES
    if offset < BIQUAD_ROW_BYTES or end + BIQUAD_ROW_BYTES > len(code):
        raise ValueError(f"code buffer too short for biquad table + bounds at {offset:#x}")

    rows = [
        struct.unpack_from(f"<{BIQUAD_COLS}f", code, offset + r * BIQUAD_ROW_BYTES)
        for r in range(BIQUAD_GROUPS * BIQUAD_ROWS_PER_GROUP)
    ]
    all_finite = all(math.isfinite(v) for row in rows for v in row)

    row_prev = struct.unpack_from(f"<{BIQUAD_COLS}f", code, offset - BIQUAD_ROW_BYTES)
    row_next = struct.unpack_from(f"<{BIQUAD_COLS}f", code, end)

    ratios: dict[int, dict[str, tuple[float, float]]] = {}
    for col in (0, 63, 127):
        col_ratios: dict[str, tuple[float, float]] = {}
        for k, name in enumerate(ROW_NAMES):
            v0 = rows[k][col]
            v1 = rows[BIQUAD_ROWS_PER_GROUP + k][col]
            v2 = rows[2 * BIQUAD_ROWS_PER_GROUP + k][col]
            r1 = v1 / v0 if v0 != 0.0 else float("nan")
            r2 = v2 / v0 if v0 != 0.0 else float("nan")
            col_ratios[name] = (r1, r2)
        ratios[col] = col_ratios

    return {
        "offset": offset,
        "end": end,
        "size_bytes": BIQUAD_SIZE_BYTES,
        "all_finite": all_finite,
        "row_prev_minmax": (min(row_prev), max(row_prev)),
        "row_next_minmax": (min(row_next), max(row_next)),
        "ratios": ratios,
    }


def check_stage_gain_table(code: bytes, offset: int = STAGE_GAIN_OFFSET_V166) -> dict[str, object]:
    """Compare 19 little-endian f32 values at `offset` against `10^((i - 12) / 20)`."""
    if offset < 0 or offset + STAGE_GAIN_SIZE_BYTES > len(code):
        raise ValueError(f"code buffer too short for stage gain table at {offset:#x}")
    vals = struct.unpack_from(f"<{STAGE_GAIN_LEN}f", code, offset)
    max_abs_err = max(abs(vals[i] - 10.0 ** ((i - 12) / 20.0)) for i in range(STAGE_GAIN_LEN))
    return {
        "offset": offset,
        "size_bytes": STAGE_GAIN_SIZE_BYTES,
        "i0": vals[0],
        "i12": vals[12],
        "i18": vals[18],
        "max_abs_err": max_abs_err,
    }


def find_exact_table_match(
    code_new: bytes, code_old: bytes, offset: int, size: int
) -> tuple[int, int] | None:
    """Find an exact byte match of `code_old[offset:offset+size]` in `code_new`.

    Returns `(new_offset, new_offset - offset)` or `None` if not found.
    """
    needle = code_old[offset : offset + size]
    if len(needle) != size:
        raise ValueError("slice extends past end of code_old")
    idx = code_new.find(needle)
    if idx == -1:
        return None
    return idx, idx - offset


def scan_pno_descriptors(
    data: bytes, targets: tuple[int, ...] = DEFAULT_PNO_TARGETS
) -> list[tuple[int, int]]:
    """Scan a binary image for 4-byte-aligned little-endian occurrences of `targets`."""
    hits: list[tuple[int, int]] = []
    for target in targets:
        pat = struct.pack("<I", target)
        pos = 0
        while True:
            idx = data.find(pat, pos)
            if idx == -1:
                break
            rem = idx % 4
            if rem == 0:
                hits.append((target, idx))
                pos = idx + 4
            else:
                pos = idx + (4 - rem)
    return hits


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("v166_code", type=Path, help="Path to OS v1.66 bank0_CODE.bin")
    ap.add_argument("--v168", type=Path, help="Optional OS v1.68 bank0_CODE.bin")
    ap.add_argument("--pno-dir", type=Path, help="Optional target/PNO directory for static scan")
    args = ap.parse_args(argv)

    c166 = args.v166_code.read_bytes()
    bq = check_biquad_table(c166)
    print(
        f"biquad table: offset={bq['offset']:#x} end={bq['end']:#x} "
        f"size={bq['size_bytes']} finite={bq['all_finite']}"
    )
    print(f"  row -1 minmax: {bq['row_prev_minmax']}")
    print(f"  row 18 minmax: {bq['row_next_minmax']}")
    ratios_0 = bq["ratios"][0]  # type: ignore[index]
    for name in ROW_NAMES:
        r1, r2 = ratios_0[name]  # type: ignore[index]
        print(f"  i=0 {name:2s}: g1/g0={r1:.4f} g2/g0={r2:.4f}")
    for target in DEFAULT_LITERAL_TARGETS:
        refs = [f"{a:#x}" for a in find_literal_refs(c166, target)]
        print(f"  lit {target:#x}: {len(refs)} hits {refs}")

    gt = check_stage_gain_table(c166)
    print(
        f"stage gain table: offset={gt['offset']:#x} size={gt['size_bytes']} "
        f"i0={gt['i0']:.6f} i12={gt['i12']:.6f} i18={gt['i18']:.6f} "
        f"max_abs_err={gt['max_abs_err']:.3e}"
    )

    if args.v168:
        c168 = args.v168.read_bytes()
        bm = find_exact_table_match(c168, c166, BIQUAD_OFFSET_V166, BIQUAD_SIZE_BYTES)
        gm = find_exact_table_match(c168, c166, STAGE_GAIN_OFFSET_V166, STAGE_GAIN_SIZE_BYTES)
        print(f"v1.68 biquad match: {f'{bm[0]:#x} (delta {bm[1]:+#x})' if bm else 'none'}")
        print(f"v1.68 stage gain match: {f'{gm[0]:#x} (delta {gm[1]:+#x})' if gm else 'none'}")

    if args.pno_dir:
        for name in ("core1_l2.bin", "core2_l2.bin", "core1_sram.bin", "core2_sram.bin"):
            p = args.pno_dir / name
            if not p.exists():
                print(f"pno {name}: MISSING")
                continue
            hits = scan_pno_descriptors(p.read_bytes())
            fmt = [(hex(t), hex(o)) for t, o in hits]
            print(f"pno {name}: {len(hits)} hits {fmt}")

    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
