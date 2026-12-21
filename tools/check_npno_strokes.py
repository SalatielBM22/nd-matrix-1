"""Verify .npno stroke table offsets across a factory backup (.ns4b).

Checks the constants mirrored by ``crates/nord-lle/src/smp_refill.rs``:
``STROKE_TABLE``, ``STROKE_SIZE``, ``CHANNELS_AT``, ``NSTROKES_AT``,
``CNSP_BASE``, ``PAGE_BYTES``, and ``GRID_ORIGIN``.

Reads ``NS4_FACTORY_BACKUP`` (defaulting to
``.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b``). Exits 0 with a
``SKIPPED`` message when the bank is absent.
"""

from __future__ import annotations

import os
import struct
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path

STROKE_TABLE = 0x756
STROKE_SIZE = 0x76
CHANNELS_AT = 0x64A
NSTROKES_AT = 0x64C
CNSP_BASE = 0x2C
PAGE_BYTES = 1022
GRID_ORIGIN = -148
DEFAULT_BANK = Path(".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b")


@dataclass
class StrokeReport:
    files: int = 0
    max_strokes: int = 0
    total_strokes: int = 0
    grid_aligned: int = 0
    non_monotonic: int = 0
    oob: int = 0
    bad_ch: int = 0

    def ok(self) -> bool:
        return (
            self.files > 0
            and self.total_strokes > 0
            and self.non_monotonic == 0
            and self.oob == 0
            and self.bad_ch == 0
            and self.grid_aligned == self.total_strokes
        )

    def format_line(self) -> str:
        return (
            f"files={self.files} max_strokes={self.max_strokes} "
            f"total_strokes={self.total_strokes} grid_aligned={self.grid_aligned} "
            f"non_monotonic={self.non_monotonic} oob={self.oob} bad_ch={self.bad_ch}"
        )


def check_bank(path: Path) -> StrokeReport:
    """Validate every ``.npno`` member in the ``.ns4b`` zip archive at ``path``."""
    rep = StrokeReport()
    with zipfile.ZipFile(path) as zf:
        npnos = [n for n in zf.namelist() if n.lower().endswith(".npno")]
        for name in npnos:
            fsize = zf.getinfo(name).file_size
            with zf.open(name) as fh:
                fixed = fh.read(STROKE_TABLE)
                if len(fixed) < STROKE_TABLE:
                    rep.bad_ch += 1
                    continue
                ch = struct.unpack_from(">H", fixed, CHANNELS_AT)[0]
                n = struct.unpack_from(">H", fixed, NSTROKES_AT)[0]
                rep.max_strokes = max(rep.max_strokes, n)
                table = fh.read(n * STROKE_SIZE)
            if len(table) < n * STROKE_SIZE:
                rep.oob += 1
                continue
            rep.files += 1
            if ch not in (1, 2):
                rep.bad_ch += 1
            unit = PAGE_BYTES * max(ch, 1)
            prev = -1
            for k in range(n):
                at = k * STROKE_SIZE
                off = CNSP_BASE + struct.unpack_from(">I", table, at + 8)[0]
                if off >= fsize:
                    rep.oob += 1
                if off <= prev:
                    rep.non_monotonic += 1
                prev = off
                if (off - GRID_ORIGIN) % unit == 0:
                    rep.grid_aligned += 1
                rep.total_strokes += 1
    return rep


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    path = Path(args[0]) if args else Path(os.environ.get("NS4_FACTORY_BACKUP", DEFAULT_BANK))
    if not path.is_file():
        print(f"SKIPPED: factory bank not found at {path}")
        return 0
    rep = check_bank(path)
    print(rep.format_line())
    return 0 if rep.ok() else 1


if __name__ == "__main__":
    raise SystemExit(main())
