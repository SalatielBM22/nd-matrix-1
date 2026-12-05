#!/usr/bin/env python3
"""Capture the ARM -> DSP messages of an organ key with the B3 percussion edits applied.

The B3 percussion edits `Edt_Org_Preset_kB3PercEnable/Harmonic/Speed/Level` (ids `0x16B`,
`0x177`, `0x178`, `0x179`) are dispatched through the real layer client (`arm_edit_capture`) on
organ layer A, then note 60 is played (`arm_zone_capture` rig) and the messages of key-down and
key-up are written as CSV (derived values only). `diff` lists the words that differ from the
all-off run.

    uv run --with unicorn python tools/arm_organ_perc.py <bank0_CODE.bin> <bank0_SRAM.bin> \
        --cache target/keydown.snap --csv docs/research/data/organ-percussion-keys.csv

Evidence: `docs/research/organ-percussion-path.md`.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import arm_edit_capture as ec
import arm_zone_capture as zc

PERC_IDS = {"enable": 0x16B, "harmonic": 0x177, "speed": 0x178, "level": 0x179}
# (enable, harmonic, speed, level) settings swept; 0 = off / 2nd / slow(Normal?) / normal.
SETTINGS = [
    (0, 0, 0, 0),
    (1, 0, 0, 0),
    (1, 1, 0, 0),
    (1, 0, 1, 0),
    (1, 0, 0, 1),
    (1, 1, 1, 1),
]
CSV_HEADER = "setting,note,phase,tick,core,dm_word,value"


def setting_name(s: tuple[int, int, int, int]) -> str:
    """`E1H0S0L0`-style label of an (enable, harmonic, speed, level) setting."""
    return f"E{s[0]}H{s[1]}S{s[2]}L{s[3]}"


def apply_perc(setup: zc.Setup, s: tuple[int, int, int, int], layer: int = 0) -> list:
    """Dispatch the four percussion ids with values `s`; returns the messages the edits sent."""
    store = setup.stores[layer].address if hasattr(setup.stores[layer], "address") else None
    store = store if store is not None else setup.stores[layer]
    sent: list = []
    for (_name, edit_id), value in zip(PERC_IDS.items(), s, strict=True):
        during, later, _err = ec.apply_value(setup.emu, store, edit_id, value, window=400_000)
        sent += during + later
    return sent


def diff_words(
    base: list[tuple[int, int]], other: list[tuple[int, int]]
) -> list[tuple[int, int, int | None]]:
    """`(dm_word, value, base_value_or_None)` of the last write per word that differs."""
    b = dict(base)
    return [(w, v, b.get(w)) for w, v in dict(other).items() if b.get(w) != v]


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path, nargs="?")
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--csv", type=Path)
    ap.add_argument("--notes", type=int, nargs="*", default=[60])
    ap.add_argument("--ticks", type=int, default=70)
    ap.add_argument(
        "--settle",
        type=int,
        default=0,
        help="ticks after the edits (the record update lands at ~230)",
    )
    ap.add_argument("--settings", type=int, nargs="*", help="indices into SETTINGS (default all)")
    ns = ap.parse_args(argv)
    setup = zc.prepare(ns.image, ns.sram, ns.cache)
    setup.keep({0})
    zc.install_organ_model(setup, 0)
    setup.freeze()
    lines: list[str] = []
    chosen = [SETTINGS[i] for i in ns.settings] if ns.settings else SETTINGS
    for s in chosen:
        setup.reset()
        sent = apply_perc(setup, s)
        setup.rig.tick(ns.settle)
        setup.freeze()
        print(f"{setting_name(s)}: edit messages {len(sent)}", flush=True)
        lines += [
            f"{setting_name(s)},0,edit,0,{m.core},{m.dm_word:#x},{m.word2:#010x}"
            for m in sent
            if m.chip == "PNO"
        ]
        for note in ns.notes:
            _rows, on, off = zc.key_run(setup, "organ", 0, note, 100, ns.ticks, ns.ticks)
            for phase, msgs in (("on", on), ("off", off)):
                lines += [
                    f"{setting_name(s)},{note},{phase},{t},{m.core},{m.dm_word:#x},{m.word2:#010x}"
                    for t, m in msgs
                    if m.chip == "PNO"
                ]
    if ns.csv:
        ns.csv.write_text(CSV_HEADER + "\n" + "\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
