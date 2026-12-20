#!/usr/bin/env python3
"""Build `docs/research/data/arm-addr-v166-v168.csv`: v1.66 ARM address -> v1.68 address.

The probe scripts `tools/arm_*.py` keep the v1.66 address of every function and cell they hook as a
module level `0xC0xxxxxx` constant. `arm_layout.bind` rewrites the 27 harness constants; this table
carries every other address the scripts name, so `arm_layout.translate_modules` can rebind them
when the loaded image is v1.68.

    python tools/arm_addr_table.py OLD_bank0_CODE.bin NEW_bank0_CODE.bin --out table.csv

Code and literal-pool data go through `fw_addr_map.map_address` (masked instruction windows). A
rodata address that mapping cannot place is matched by its bytes: the first of `BYTE_WINDOWS`
that occurs exactly once in the new image decides. Runtime addresses (bss, heap, device) hold no
file bytes, so they stay `unmapped`: the script that names one must be ported by hand.
Derived values only: addresses and counts, no firmware word (D20, D128).
"""

from __future__ import annotations

import argparse
import csv
import re
import sys
from pathlib import Path

import fw_addr_map as fm

LOAD_BASE = 0xC000_0000
BYTE_WINDOWS = (32, 64, 128)
LITERAL = re.compile(r"0xC0[0-9A-Fa-f]{6}", re.IGNORECASE)
TOOLS = Path(__file__).resolve().parent


def literals(paths: list[Path]) -> list[int]:
    """Distinct `0xC0xxxxxx` literals of the given source files, ascending."""
    found: set[int] = set()
    for p in paths:
        found.update(int(m, 16) for m in LITERAL.findall(p.read_text(encoding="utf-8")))
    return sorted(found)


def map_bytes(old: bytes, new: bytes, address: int) -> tuple[int, int] | None:
    """New address of the bytes at `address` of `old`, when a window occurs once in `new`."""
    pos = address - LOAD_BASE
    for size in BYTE_WINDOWS:
        chunk = old[pos : pos + size]
        if pos < 0 or len(chunk) < size or not any(chunk):
            continue
        first = new.find(chunk)
        if first >= 0 and new.find(chunk, first + 1) < 0:
            return LOAD_BASE + first, size
    return None


def map_delta(
    old: bytes, new: bytes, address: int, deltas: list[int], size: int = 16
) -> tuple[int, int] | None:
    """`address + d` for the first neighbour delta `d` whose masked `size` words equal the old ones.

    Mid-function addresses (a hook inside a routine) have no unique window of their own, but they
    move with the routine around them, so the delta of a mapped neighbour is tried and checked.
    """
    pos = address - LOAD_BASE
    ow = fm.masked(fm.words(old[pos : pos + 4 * size]))
    for d in dict.fromkeys(deltas):
        q = pos + d
        if q < 0 or q + 4 * size > len(new):
            continue
        if len(ow) == size and fm.masked(fm.words(new[q : q + 4 * size])) == ow:
            return LOAD_BASE + q, size
    return None


def build(old: bytes, new: bytes, addresses: list[int]) -> list[tuple[int, int | None, str, int]]:
    """Rows `(old, new or None, kind, support)`.

    kind is `code`, `data` (window or literal pool), `delta` (neighbour delta, checked),
    `bytes` (unique byte window) or `unmapped`.
    """
    oi, ni = fm.Image(old), fm.Image(new)
    mapped: dict[int, int] = {}
    kinds: dict[int, tuple[str, int]] = {}
    for a in addresses:
        r = fm.map_address(oi, ni, a)
        if r is not None:
            mapped[a] = r[1]
            kinds[a] = (r[0], r[2])
    anchors = sorted(mapped)
    rows: list[tuple[int, int | None, str, int]] = []
    for a in addresses:
        if a in mapped:
            rows.append((a, mapped[a], *kinds[a]))
            continue
        near = sorted(anchors, key=lambda x: abs(x - a))[:4]
        d = map_delta(old, new, a, [mapped[x] - x for x in near])
        if d is not None:
            rows.append((a, d[0], "delta", d[1]))
            continue
        b = map_bytes(old, new, a)
        rows.append((a, b[0], "bytes", b[1]) if b else (a, None, "unmapped", 0))
    return rows


def write_csv(rows: list[tuple[int, int | None, str, int]], out: Path) -> None:
    with out.open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["v166", "v168", "kind", "support"])
        for a, n, kind, sup in rows:
            w.writerow([f"{a:#010x}", "" if n is None else f"{n:#010x}", kind, sup])


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("old", type=Path, help="v1.66 bank0_CODE.bin")
    ap.add_argument("new", type=Path, help="v1.68 bank0_CODE.bin")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--scripts", type=Path, nargs="*", help="default: tools/arm_*.py")
    ns = ap.parse_args(argv)
    scripts = ns.scripts or sorted(TOOLS.glob("arm_*.py"))
    rows = build(ns.old.read_bytes(), ns.new.read_bytes(), literals(scripts))
    write_csv(rows, ns.out)
    kinds = {
        k: sum(1 for r in rows if r[2] == k) for k in ("code", "data", "delta", "bytes", "unmapped")
    }
    print(f"{len(rows)} addresses: {kinds}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
