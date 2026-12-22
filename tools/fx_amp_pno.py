#!/usr/bin/env python3
"""Do the organ chip's own copies of the Amp drive and cabinet routines give the FX chip output?

The organ FX units run on the PNO DSP chip: its boot installs the drive routine at pc `0x1235AA`
and the cabinet at `0x1236F8` (copies of FX core 2 `0x1228CF` and `0x122A1D`). The committed
goldens of the Rust port (`fx/tests_amp_golden.rs`, `fx/tests_cabinet_golden.rs`) were recorded
from the FX core 2 copies. This runs the PNO core 1 copies in the `sharc-fx` oracle on the same
context, words and input, and compares the output word for word.

    python tools/fx_amp_pno.py FX/core2_sram.bin PNO/core1_sram.bin amp.csv \\
        --binary target/release/sharc-fx

`amp.csv` is the `fx_clients.py --slots ... --slot Amp --units 3 --types-only` capture (local).
Prints counts only (D20, D128). Note: `docs/research/fx-amp-pno-lane.md`.
"""

from __future__ import annotations

import argparse
import re
import struct
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import fx_amp_cabinet as cab
import fx_amp_types as at
import fx_biquad_check as fb
import fx_leslie_run as leslie
import fx_oracle as fo

REPO = Path(__file__).resolve().parent.parent
FX_DIR = REPO / "crates/nord-core/src/fx"
#: VERIFIED (this tool and `tools/fx_cabinet_copies.py`, OS v1.66): `(start, end)` short-word pcs.
#: The drive routine is `0x14E` short words and ends where cabinet A starts.
FX2_DRIVE, PNO_DRIVE = (0x1228CF, 0x122A1C), (0x1235AA, 0x1236F7)
FX2_CABINET, PNO_CABINET = (0x122A1D, 0x122B1D), (0x1236F8, 0x1237F8)
DRIVE_WORDS = 0x14E
#: EMPIRICAL: the organ chip's pass context (`tools/fx_leslie_run.py`): run one PNO core 1 pass to
#: `0x1212E7` so `MODE1` and the M registers are those of the pass that calls the routines.
PNO_PASS = (
    "--entry", "0x121007", *(a for d in leslie.PASS_DEVS for a in ("--dev", d)),
    "--flag", "1=1", "--trigger", "0xB00E1", "--stop-at", "0x1212E7", "--max", "3000000",
)  # fmt: skip
#: `(golden name prefix, amp type, kAmpDrive)` of `tools/fx_amp_types.py golden`.
CASES = (("TWIN", 1, 14.0), ("JC", 3, 100.0), ("TWIN_MAX", 1, 127.0))
#: `kAmpDrive` of the per type comparison of the two chips.
OTHER_DRIVE = 64.0


def golden_array(text: str, name: str) -> list[int]:
    """The words of `pub const NAME: [u32; N]` in a committed golden file."""
    m = re.search(rf"pub const {name}: \[u32; (\d+)\] = \[(.*?)\];", text, re.S)
    if not m:
        raise KeyError(name)
    words = [int(w, 16) for w in re.findall(r"0x[0-9a-fA-F]+", m.group(2))]
    if len(words) != int(m.group(1)):
        raise ValueError(f"{name}: {len(words)} words, {m.group(1)} declared")
    return words


def parcels(sram: bytes, start: int, length: int) -> list[int]:
    """`length` short words from pc `start` of a flat SRAM image (byte = 2 pc)."""
    return [p for (p,) in struct.iter_unpack("<H", sram[2 * start : 2 * (start + length)])]


def differing_words(a: list[int], b: list[int]) -> int:
    if len(a) != len(b):
        raise ValueError(f"lengths differ: {len(a)} and {len(b)}")
    return sum(x != y for x, y in zip(a, b, strict=True))


def oracle(image: str, binary: Path, rt, cases: list[dict[int, int]], dumps: set[int]):
    """`fo.run_oracle` with the organ chip's pass context in place of the FX one."""
    saved = fo.PASS_ARGS
    fo.PASS_ARGS = list(PNO_PASS)
    try:
        return fb.parse_dumps(fo.run_oracle(image, binary, rt, cases, dumps))
    finally:
        fo.PASS_ARGS = saved


def run_drive(
    image: str,
    binary: Path,
    span: tuple[int, int],
    static: dict[int, int],
    words: dict[int, int],
    drive: float,
    signal: list[int],
    organ: bool = True,
) -> list[int]:
    """Output words of the drive routine at `span` of `image`: 8 words per call, state carried."""
    ctx = dict(static)
    for off, w in words.items():
        ctx[at.CTX_BASE + off] = w
    ctx[at.CTX_BASE - 0x20] = at.bits(drive / 127.0)
    ctx[at.CTX_BASE - 0x1F] = at.bits(at.settled_phase(drive))
    n = at.WORDS_PER_CALL
    sets = {"I0": at.IN_ADDR, "I1": at.CTX_BASE, "M0": 0, "M2": 2, "M9": 1}
    rt = fo.Routine("amp", *span, sets, lambda *a: None, lambda r: {}, ctx)
    cases = [{at.IN_ADDR + k: signal[c * n + k] for k in range(n)} for c in range(len(signal) // n)]
    dumps = {at.IN_ADDR + k for k in range(n)}
    if organ:
        res = oracle(image, binary, rt, cases, dumps)
    else:
        res = fb.parse_dumps(fo.run_oracle(image, binary, rt, cases, dumps))
    return [res[c][at.IN_ADDR + k] for c in range(len(cases)) for k in range(n)]


def run_cabinet(
    image: str, binary: Path, span: tuple[int, int], mem: dict[int, int], words: list[int]
) -> list[int]:
    """Output words of the cabinet routine at `span`: 4 words per call, state carried."""
    sets = {"I0": at.IN_ADDR, "I1": cab.CAB_CTX, "M0": 0, "M2": 2, "M9": 1}
    rt = fo.Routine("cab", *span, sets, lambda *a: None, lambda r: {}, mem)
    cases = [{at.IN_ADDR + k: words[c * 4 + k] for k in range(4)} for c in range(len(words) // 4)]
    res = oracle(image, binary, rt, cases, {at.IN_ADDR + k for k in range(4)})
    return [res[c][at.IN_ADDR + k] for c in range(len(cases)) for k in range(4)]


def compare(fx2: str, pno1: str, capture: Path, binary: Path) -> list[tuple[str, int, int]]:
    """`(case, differing words, words)` of the PNO copies against the committed FX goldens."""
    goldens = (FX_DIR / "tests_amp_golden.rs").read_text()
    types = at.read_csv(REPO / "docs/research/data/fx-amp-types.csv")
    static = at.static_image(pno1, binary)
    out = []
    for name, kind, drive in CASES:
        signal = golden_array(goldens, f"{name}_FRAMES_IN")
        got = run_drive(pno1, binary, PNO_DRIVE, static, types[kind], drive, signal)
        want = golden_array(goldens, f"{name}_FRAMES_OUT")
        out.append((f"drive {name}", differing_words(got, want), len(want)))
    signal = [at.bits(x) for x in cab.chain_input()]
    signal = signal[: (len(signal) // 8) * 8]
    mid = run_drive(pno1, binary, PNO_DRIVE, static, types[1], cab.CHAIN_DRIVE, signal)
    mem = cab.cabinet_memory(binary, pno1, capture, 1)
    got = run_cabinet(pno1, binary, PNO_CABINET, mem, mid)
    want = golden_array((FX_DIR / "tests_cabinet_golden.rs").read_text(), "CHAIN_OUT")
    out.append(("drive + cabinet TWIN", differing_words(got, want), len(want)))
    # the other types have no committed golden: both chips live on the same input
    signal = [at.bits(x) for x in at.test_signal()]
    for kind in range(1, 7):
        ours = run_drive(pno1, binary, PNO_DRIVE, static, types[kind], OTHER_DRIVE, signal)
        theirs = run_drive(fx2, binary, FX2_DRIVE, static, types[kind], OTHER_DRIVE, signal, False)
        name = f"drive {at.TYPE_NAMES[kind]} against FX core 2"
        out.append((name, differing_words(ours, theirs), len(theirs)))
    taps = (FX_DIR / "fw_cabinet_taps.rs").read_text()
    impulse = [at.bits(1.0)] + [0] * (2 * cab.TAPS - 1)
    for kind, label in cab.CABINETS:
        mem = cab.cabinet_memory(binary, pno1, capture, kind)
        got = run_cabinet(pno1, binary, PNO_CABINET, mem, impulse)[0::2]
        want = golden_array(taps, f"TAPS_{kind}")
        out.append((f"cabinet {label} taps", differing_words(got, want), len(want)))
    return out


def main(argv: list[str]) -> int:  # pragma: no cover - needs the firmware images and sharc-fx
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("fx_core2")
    ap.add_argument("pno_core1")
    ap.add_argument("capture", type=Path)
    ap.add_argument("--binary", type=Path, default=REPO / "target/release/sharc-fx")
    a = ap.parse_args(argv)
    fx2, pno1 = Path(a.fx_core2).read_bytes(), Path(a.pno_core1).read_bytes()
    diff = differing_words(
        parcels(fx2, FX2_DRIVE[0], DRIVE_WORDS), parcels(pno1, PNO_DRIVE[0], DRIVE_WORDS)
    )
    print(f"drive code: {diff} of {DRIVE_WORDS} short words differ")
    rows = compare(a.fx_core2, a.pno_core1, a.capture, a.binary)
    for name, bad, total in rows:
        print(f"{name}: {bad} of {total} output words differ")
    return 0 if diff == 0 and all(bad == 0 for _, bad, _ in rows) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
