#!/usr/bin/env python3
"""Decode the `\\0sty` chunk of the factory `.nsmp4` files and score the rules against programs.

The chunk is the per-sample preset a normal sample load writes into a Synth layer (manual p.29).
`crates/nord-core/src/cbin/sample_style.rs` decodes three bytes of it; this tool reproduces the
rules and counts how many factory SAMPLES layers still store the value (a layer that keeps its
preset stores it, a programmer's edit breaks the match). See
`docs/research/sample-style-chunk.md`.

    cargo run --release -p nord-tools --bin sample_style_probe -- BACKUP.ns4b > layers.jsonl
    python tools/sample_style_decode.py BACKUP.ns4b layers.jsonl

Prints counts only; no sample bytes leave the backup.
"""

from __future__ import annotations

import json
import struct
import sys
import zipfile
from collections.abc import Iterable
from pathlib import Path

# Mirror of `crates/nord-core/src/cbin/sample_style.rs`; the provenance of each item is given there.
# ASSUMED: bound, every factory `\0sty` chunk has 92 or 108 bytes (research note s1).
STY_MIN_LEN = 82
# EMPIRICAL: byte offsets fitted against the stored layers; this script prints the match counts
# (velocity 178, vibrato 202, release 149 of 213 SAMPLES layers, Factory Restore RevK v1.66).
AMP_VELOCITY, VIBRATO_RATE, RELEASE = 3, 7, 79
# ASSUMED: the 4.2 extension (one library family, 13 layers) stores the release at +98 if +95 == 1.
EXT_FLAG, EXT_RELEASE = 95, 98
# EMPIRICAL: raw 74 (5.5 Hz) is the stored rate of the layers whose byte +7 is 0.
VIBRATO_RAW_DEFAULT = 74


def parse_chunks(data: bytes) -> list[tuple[bytes, bytes]]:
    """`(tag, payload)` of the big-endian chunks of an `.nsmp4` (they start at `0x3C`)."""
    out, p = [], 0x3C
    while p + 12 <= len(data):
        tag = data[p : p + 4]
        (length,) = struct.unpack(">I", data[p + 8 : p + 12])
        if p + 12 + length > len(data):
            break
        out.append((tag, data[p + 12 : p + 12 + length]))
        p += 12 + length
    return out


def decode_style(sty: bytes) -> dict | None:
    """The decoded preset of a `\\0sty` payload, `None` when it is too short."""
    if len(sty) < STY_MIN_LEN:
        return None
    extended = len(sty) > EXT_RELEASE and sty[EXT_FLAG] == 1
    vib = sty[VIBRATO_RATE]
    return {
        "amp_velocity": min(sty[AMP_VELOCITY], 3),
        "release_knob": min(sty[EXT_RELEASE] if extended else sty[RELEASE], 127),
        "vibrato_raw": VIBRATO_RAW_DEFAULT if vib == 0 else min(vib - 1, 127),
    }


def vibrato_hz(raw: int) -> float:
    return 2.0 + 6.0 * raw / 127.0


def read_styles(backup: Path) -> dict[str, dict]:
    """Decoded preset per `.nsmp4` entry of the backup."""
    styles = {}
    with zipfile.ZipFile(backup) as z:
        for name in z.namelist():
            if not name.endswith(".nsmp4"):
                continue
            for tag, payload in parse_chunks(z.read(name)):
                if tag == b"\x00sty":
                    style = decode_style(payload)
                    if style:
                        styles[name] = style
    return styles


def score(layers: Iterable[dict], styles: dict[str, dict]) -> dict[str, tuple[int, int]]:
    """`(matches, total)` per rule over the layers whose sample has a decoded chunk."""
    counts = {k: [0, 0] for k in ("amp_velocity", "vibrato", "release", "decay_hold", "attack0")}
    for layer in layers:
        style = styles.get(layer.get("entry"))
        if style is None:
            continue
        hits = {
            "amp_velocity": style["amp_velocity"] == layer["amp_velocity"],
            "vibrato": abs(vibrato_hz(style["vibrato_raw"]) - layer["vib_rate_hz"]) < 0.002,
            "release": style["release_knob"] == layer["amp_knobs"][2],
            "decay_hold": layer["amp_knobs"][1] == 127,
            "attack0": layer["amp_knobs"][0] == 0,
        }
        for key, hit in hits.items():
            counts[key][0] += int(hit)
            counts[key][1] += 1
    return {k: (v[0], v[1]) for k, v in counts.items()}


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__)
        return 2
    styles = read_styles(Path(argv[1]))
    layers = [json.loads(line) for line in Path(argv[2]).read_text().splitlines() if line]
    for rule, (hit, total) in score(layers, styles).items():
        pct = 100.0 * hit / total if total else 0.0
        print(f"{rule:14} {hit:4} / {total:4}  {pct:5.1f} %")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
