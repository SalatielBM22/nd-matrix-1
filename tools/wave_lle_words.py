#!/usr/bin/env python3
"""P-block words the ARM left in PNO core 2 for the WAVETABLE / SUPER layers of a loaded program.

`tools/arm_dsp_live.py ... --log <dir>` writes `<dir>/PNO2.script` (lines `tick addr word`, the
ARM stores into the core 2 DM). The oscillator program block of strip slot `s` is
`P = 0xC169A + 0x96 s` (`docs/research/synth-p-writer.md`); layer A / B / C
use slots 0 / 2 / 4 (the odd slots keep the boot words). This reads the last store per word and
prints CSV rows (the evidence table of `docs/research/wave-lle-p-words.md`; the rows are not
committed as a data file, D128):

    program,layer,slot,osc,unison,p_index,word

    python tools/wave_lle_words.py "Gravity Whl" a 2 wavetable <dir>/PNO2.script
"""

from __future__ import annotations

import csv
import io
import sys
from pathlib import Path

P_ORIGIN = 0xC169A
P_SLOT_WORDS = 0x96
LAYER_SLOT = {"a": 0, "b": 2, "c": 4}
# The words kept: the lane ratios and weight groups `P[-32 .. 3]` and the two gains `P[16 .. 17]`.
KEPT = [*range(-32, 4), 16, 17]


def last_words(lines: list[str]) -> dict[int, int]:
    """`dm address -> last stored word` of a message script (`tick addr word` per line)."""
    out: dict[int, int] = {}
    for ln in lines:
        t = ln.split()
        if len(t) == 3:
            out[int(t[1], 0)] = int(t[2], 0)
    return out


def slot_words(stores: dict[int, int], slot: int) -> dict[int, int]:
    """`p_index -> word` of the kept indices the script stored for `slot`."""
    base = P_ORIGIN + P_SLOT_WORDS * slot
    return {i: stores[base + i] for i in KEPT if base + i in stores}


def csv_rows(program: str, layer: str, osc: str, unison: int, words: dict[int, int]) -> list[str]:
    slot = LAYER_SLOT[layer]
    out = io.StringIO()
    wr = csv.writer(out, lineterminator="\n")
    for i, w in sorted(words.items()):
        wr.writerow([program, layer, slot, osc, unison, i, f"0x{w:08x}"])
    return out.getvalue().splitlines()


def main(argv: list[str]) -> int:
    if len(argv) != 6:
        print(__doc__)
        return 2
    program, layer, unison, osc, script = argv[1:]
    stores = last_words(Path(script).read_text().splitlines())
    words = slot_words(stores, LAYER_SLOT[layer])
    print("\n".join(csv_rows(program, layer, osc, int(unison), words)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
