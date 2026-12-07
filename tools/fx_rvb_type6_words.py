#!/usr/bin/env python3
"""The 64 type words of reverb type 6 (Stage, no variation), derived from type 7 and the tap probe.

Type 6 and type 7 differ only in the length words of the second ring (`0xC1A79`, `0xC1A7C`,
`0xC1A89`, `0xC1A8A`, `0xC1A8C` on core 2 row 0 in the probe run, which the committed type words
address on core 1 row 0, `+ 0xA0`); the tap block `0x94384 ..` is identical. So the words are
those of type 7 (`fx-type-words.csv`, kind synth) with the differing words taken from the probe
(`fx-reverb-tapprobe.csv`, `tools/fx_rvb_tap_probe.py`).

    python tools/fx_rvb_type6_words.py            # rewrite fx-reverb-type6-words-derived.csv
    python tools/fx_rvb_type6_words.py --check    # exit 1 when the committed file is stale

Evidence and limits: `docs/research/reverb-leftovers.md`.
"""

from __future__ import annotations

import argparse
import csv
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import fx_rvb_tap_probe as probe

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs" / "research" / "data"
OUT = DATA / "fx-reverb-type6-words-derived.csv"
#: The committed type words address the row of core 1 unit L0; the probe ran on core 2 row 0.
ROW_REF, ROW, ROW_WORDS = 0xC1AC8, 0xC1A28, 108
SHIFT = ROW_REF - ROW


def type_rows(path: Path, rvb_type: int, kind: str = "synth") -> dict[int, int]:
    """`{dm_word: word}` of the committed ARM type words of `rvb_type` for `kind`."""
    out: dict[int, int] = {}
    with path.open(encoding="utf-8", newline="") as fh:
        for r in csv.DictReader(fh):
            if (r["slot"], r["type"], r["kinds"]) == ("Rvb", str(rvb_type), kind):
                out.setdefault(int(r["dm_word"], 16), int(r["word"], 16))
    return out


def derive(seven: dict[int, int], probe6: dict[int, int], probe7: dict[int, int]) -> dict[int, int]:
    """Type 6 words: those of type 7, with the words the probe shows differing replaced."""
    lo, hi = probe.TAP_RANGE
    changed = probe.diff_words(probe6, probe7)
    if any(lo <= a <= hi for a in changed):
        raise ValueError("the tap block differs between type 6 and 7")
    out = dict(seven)
    for addr, (w6, _w7) in changed.items():
        if w6 is None:
            raise ValueError(f"type 6 does not write {addr:#x}")
        ref = addr + SHIFT if ROW <= addr < ROW + ROW_WORDS else addr
        if ref not in out:
            raise ValueError(f"type 7 does not write {ref:#x}")
        out[ref] = w6
    return out


def build() -> dict[int, int]:
    rows = probe.read_rows(DATA / "fx-reverb-tapprobe.csv")
    return derive(type_rows(DATA / "fx-type-words.csv", 7), rows[6], rows[7])


def render(words: dict[int, int]) -> str:
    return "dm_word,word\n" + "".join(f"{a:#x},{w:#010x}\n" for a, w in sorted(words.items()))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ns = ap.parse_args(argv)
    text = render(build())
    if ns.check:
        return 0 if OUT.read_text(encoding="utf-8") == text else 1
    OUT.write_text(text, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
