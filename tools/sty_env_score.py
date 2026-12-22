#!/usr/bin/env python3
"""Compare the envelope bytes of `\\0sty` (79..88) with the knobs stored in factory layers (OQ77).

    cargo run --release -p nord-tools --bin sample_style_probe -- BACKUP.ns4b > layers.jsonl
    python tools/sty_env_score.py BACKUP.ns4b layers.jsonl

Prints counts only; no sample bytes leave the backup.
"""

from __future__ import annotations

import json
import sys
import zipfile
from collections.abc import Iterable
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import sample_style_decode as ssd


def score(layers: Iterable[dict], styles: dict[str, bytes]) -> dict[str, tuple[int, int]]:
    """`(matches, layers considered)` per reading of the envelope bytes."""
    counts: dict[str, list[int]] = {}

    def add(name: str, hit: bool) -> None:
        entry = counts.setdefault(name, [0, 0])
        entry[0] += int(hit)
        entry[1] += 1

    for layer in layers:
        sty = styles.get(layer.get("entry"))
        if sty is None or len(sty) < 89:
            continue
        attack, decay, release = layer["amp_knobs"]
        add("release = byte 79", sty[79] == release)
        add("release = max of 79..81", max(sty[79:82]) == release)
        add("attack 0 while byte 88 is clear", attack == 0 and not sty[88])
        if set(sty[85:88]) != {127}:
            add("decay = one of 85..87, bytes not all 127", decay in sty[85:88])
    return {k: (v[0], v[1]) for k, v in counts.items()}


def main(argv: list[str]) -> int:  # pragma: no cover - needs the local backup
    if len(argv) != 3:
        print(__doc__)
        return 2
    styles = {}
    with zipfile.ZipFile(argv[1]) as backup:
        for name in backup.namelist():
            if name.endswith(".nsmp4"):
                for tag, payload in ssd.parse_chunks(backup.read(name)):
                    if tag == b"\x00sty":
                        styles[name] = payload
    layers = [json.loads(line) for line in Path(argv[2]).read_text().splitlines() if line]
    for rule, (hit, total) in score(layers, styles).items():
        print(f"{rule:42} {hit:4} / {total:4}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
