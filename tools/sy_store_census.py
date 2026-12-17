#!/usr/bin/env python3
"""Static census of every SY SHARC store, with the base register traced to its source.

Tenth angle on the SY pitch entry hunt (docs/research/sy-pitch-store-census.md). Earlier hunts
watched the window `DM(0x93500 .. 0x935A0)` in runs and grepped the SY listing for literals. This
tool classifies **every** DM store of the listing (`target/oracle/sy2.lst`, `adi_dis.py` output)
by how its address is formed, so the sites that a run could miss (stores through a pointer loaded
from memory) are listed with their source word.

    python tools/sy_store_census.py target/oracle/sy2.lst [--list]

Classes (per store): `abs` literal address; `const` base register set by a literal in the same
straight line run, plus offset; `mem` base register loaded from `DM(word)` (source word reported);
`reg` base copied from another register; `unknown` no definition seen in the run (`LOOKBACK`
instructions, reset at every flow change). A store can reach the window when its resolved address
(or, for `const` with a post-modify, its base) lies in the window; `mem` and `reg` sites are
reported, not resolved. The tracker is linear (ASSUMED approximation, same as `arm_const_track`).

Provenance tags follow `.agents/rules/provenance-in-code.md`; no firmware word is printed.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

# VERIFIED: pitch window of the SY audio ISR step 3 (`i5 = 0x9354A` at 0x1C0679, table
# 0x9354A..0x9358D), docs/research/sy-pitch-entry-writer.md s2, `sy_flash_census.PITCH_WINDOW`.
WINDOW = (0x93500, 0x935A0)
# ASSUMED: a base register definition further back than this many instructions is not tracked.
LOOKBACK = 48

_LINE = re.compile(r"^([0-9A-F]{6}) ((?:[0-9a-f]{4} ?)+) +(.*)$")
_STORE = re.compile(r"\b(dm|pm)\(([^()]*)\)\s*=\s*(?![dp]m\()")
_DEF = re.compile(r"\b(i\d+)\s*=\s*(0x[0-9a-fA-F]+|dm\([^()]*\)|[ir]\d+)(?=\s*(?:,|$|\())")
_MODIFY = re.compile(r"\b(i\d+)\s*=\s*modify\s*\(")
_FLOW = re.compile(r"\b(jump|call|rts|rti|do \(pc)\b")


@dataclass(frozen=True)
class Store:
    """One store site and how its address is formed."""

    pc: int
    space: str
    kind: str  # abs | const | mem | reg | unknown
    base: str  # register name or ""
    value: int | None  # resolved base (const / abs) or source word (mem)
    offset: int | None
    text: str

    def address(self) -> int | None:
        if self.kind == "abs":
            return self.value
        if self.kind == "const" and self.value is not None and self.offset is not None:
            return self.value + self.offset
        return None

    def in_window(self) -> bool:
        a = self.address()
        return a is not None and WINDOW[0] <= a < WINDOW[1]


def parse_listing(text: str) -> list[tuple[int, str]]:
    """Return `(pc, instruction text)` rows of an `adi_dis.py` listing."""
    rows: list[tuple[int, str]] = []
    for line in text.splitlines():
        m = _LINE.match(line)
        if m:
            rows.append((int(m.group(1), 16), m.group(3)))
    return rows


def _num(s: str) -> int | None:
    try:
        v = int(s, 0)
    except ValueError:
        return None
    return v - (1 << 32) if v >= 0xFFFF_FF00 else v


def _split_operand(op: str) -> tuple[str, int | None, str] | None:
    """Split a DM operand: `(base register, offset, absolute | kind)`.

    Forms: `0xADDR` (absolute), `iN,off` / `off,iN` (offset or modifier), `iN,mK` / `mK,iN`.
    """
    parts = [p.strip() for p in op.split(",")]
    if len(parts) == 1:
        v = _num(parts[0])
        return ("", v, "abs") if v is not None else None
    regs = [p for p in parts if re.fullmatch(r"i\d+", p)]
    if len(regs) != 1:
        return None
    other = parts[1] if parts[0] == regs[0] else parts[0]
    v = _num(other)
    if v is not None:
        return regs[0], v, "off"
    return regs[0], None, "mod"


def census(rows: Iterable[tuple[int, str]]) -> list[Store]:
    """Classify every DM store of the listing."""
    defs: dict[str, tuple[str, int | None, int]] = {}
    out: list[Store] = []
    for idx, (pc, text) in enumerate(rows):
        for m in _STORE.finditer(text):
            if m.group(1) != "dm":
                continue
            sp = _split_operand(m.group(2))
            if sp is None:
                out.append(Store(pc, "dm", "unknown", "", None, None, text))
                continue
            base, off, form = sp
            if form == "abs":
                out.append(Store(pc, "dm", "abs", "", off, 0, text))
                continue
            d = defs.get(base)
            if d is None or idx - d[2] > LOOKBACK:
                out.append(Store(pc, "dm", "unknown", base, None, off, text))
            elif d[0] == "const":
                out.append(
                    Store(pc, "dm", "const", base, d[1], off if form == "off" else None, text)
                )
            elif d[0] == "mem":
                out.append(Store(pc, "dm", "mem", base, d[1], off, text))
            else:
                out.append(Store(pc, "dm", "reg", base, d[1], off, text))
        # definitions made by this instruction apply to the following ones
        for mm in _MODIFY.finditer(text):
            defs.pop(mm.group(1), None)
        for dm_ in _DEF.finditer(text):
            reg, src = dm_.group(1), dm_.group(2)
            if src.startswith("0x"):
                defs[reg] = ("const", _num(src), idx)
            elif src.startswith("dm("):
                a = _split_operand(src[3:-1])
                if a is not None and a[2] == "abs":
                    defs[reg] = ("mem", a[1], idx)
                else:
                    defs[reg] = ("reg", None, idx)
            else:
                defs[reg] = ("reg", None, idx)
        if _FLOW.search(text):
            defs.clear()
    return out


def summarize(stores: list[Store]) -> dict[str, object]:
    """Counts per class, window hits and the distinct pointer source words."""
    kinds = Counter(s.kind for s in stores)
    window = [s for s in stores if s.in_window()]
    mem_words = sorted({s.value for s in stores if s.kind == "mem" and s.value is not None})
    return {
        "stores": len(stores),
        "kinds": dict(kinds),
        "window_hits": [(hex(s.pc), s.text) for s in window],
        "mem_source_words": [hex(w) for w in mem_words],
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("listing", type=Path)
    ap.add_argument("--list", action="store_true", help="print every non-absolute store")
    args = ap.parse_args(argv)
    stores = census(parse_listing(args.listing.read_text()))
    s = summarize(stores)
    print(f"stores {s['stores']}  kinds {s['kinds']}")
    print(f"window hits (resolved address in 0x{WINDOW[0]:X}..0x{WINDOW[1]:X}): {s['window_hits']}")
    print(f"pointer source words (mem): {s['mem_source_words']}")
    if args.list:
        for st in stores:
            if st.kind != "abs":
                print(
                    f"{st.pc:06X} {st.kind:7} {st.base} s={st.value!r} off={st.offset!r} {st.text}"
                )
    return 0


if __name__ == "__main__":
    sys.exit(main())
