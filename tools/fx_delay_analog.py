"""Delay Analog mode (`kDlyMode`): check the fitted waveshaper law and capture the mode's words.

`check CORE1_SRAM` compares the polynomial of `crates/nord-core/src/fx/fw_delay_analog.rs` with
the 1025 entries of the firmware table in a local FX core 1 flat image. `words` (needs the local
ARM images and `unicorn`) switches each delay unit to Analog, prints the words the ARM writes and
fails when a unit faults or lacks one of them.
Nothing from the firmware is stored in the repository (`docs/research/fx-delay-analog.md`).
"""

from __future__ import annotations

import argparse
import math
import struct
import sys
from pathlib import Path

#: DM word of the table centre (`c[6]` of the delay context) and entries on each side.
TABLE_CENTRE = 0x0C204D
TABLE_HALF = 512

#: Fitted law, constant first (degree 7 least squares over all 1025 entries).
COEFFICIENTS = (0.0, 0.919995, -0.172017, -0.092643, 0.010366, 0.011907, -0.000015, -0.000925)

#: Largest error of the law against the table (OS v1.66), with a little margin.
MAX_ERROR = 2e-6

#: Context offsets every unit writes in Analog mode (`b0 b1 a` and the shaper mix); only the
#: organ unit (3) also writes its delay time pole.
REQUIRED = (-1, 0, 1, 5)
ORGAN_UNIT, TIME_OFFSET = 3, 0x19

#: Delay context origins (`c[0]`) of the synth, organ and piano units.
ORIGINS = {0: 0x0C1D0A, 3: 0x0B289A, 4: 0x0C1DDC}


def law(x: float) -> float:
    """The fitted curve at `x` (the table argument, `[-1, 1]`)."""
    y = 0.0
    for c in reversed(COEFFICIENTS):
        y = y * x + c
    return y


def table(image: bytes) -> list[float]:
    """The table entries of a flat DM image (word `w` at byte `4 w`)."""
    first, count = TABLE_CENTRE - TABLE_HALF, 2 * TABLE_HALF + 1
    if len(image) < 4 * (first + count):
        raise ValueError("image too short for the delay shaper table")
    entries = list(struct.unpack_from(f"<{count}f", image, 4 * first))
    if not all(map(math.isfinite, entries)):
        raise ValueError("the delay shaper table holds a non-finite entry")
    return entries


def max_error(entries: list[float]) -> float:
    half = len(entries) // 2
    return max(abs(law((i - half) / half) - v) for i, v in enumerate(entries))


def word_float(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word & 0xFFFFFFFF))[0]


def missing_words(unit: int, got: dict[int, int]) -> list[int]:
    """Context offsets the unit should have written and did not."""
    wanted = REQUIRED + ((TIME_OFFSET,) if unit == ORGAN_UNIT else ())
    return [o for o in wanted if o not in got]


def words(root: Path) -> int:  # pragma: no cover - firmware
    import arm_edit_capture as cap
    import fx_enable as fe

    rig = fe.Rig(
        root / "target/fw_unpacked/bank0_CODE.bin",
        root / "target/fw_unpacked/bank0_SRAM.bin",
        root / "target/settled.snap",
        root / "docs/research/arm-edit-params.csv",
    )
    params = {p.name: p for p in cap.load_params(root / "docs/research/arm-edit-params.csv", ".")}
    failed = 0
    for unit, origin in ORIGINS.items():
        address, _pump = rig.reset(unit, True)
        msgs = []
        # both ids are read as Q16.16 cells except the enable
        for name, word in (("kDlyMode", 1 << 16), ("kDlyEnable", 1)):
            p = params["Edt_Effects_" + name]
            result = cap.apply_value(rig.emu, address, p.edit_id, word, 8_000_000)
            msgs += cap.checked_messages(result, f"unit {unit} {name}")
        got = {m.dm_word - origin: m.word2 for m in msgs}
        print(
            "unit",
            unit,
            " ".join(
                f"c[{o}]={word_float(got[o]):.6g}" for o in (*REQUIRED, TIME_OFFSET) if o in got
            ),
        )
        if missing := missing_words(unit, got):
            print(f"FAIL unit {unit}: no write of c{missing}")
            failed = 1
    return failed


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check").add_argument("image", type=Path)
    sub.add_parser("words")
    args = ap.parse_args(argv)
    if args.cmd == "words":  # pragma: no cover - firmware
        return words(Path(__file__).resolve().parents[1])
    error = max_error(table(args.image.read_bytes()))
    print(f"max error {error:.3g} over {2 * TABLE_HALF + 1} entries (limit {MAX_ERROR:g})")
    return 0 if error <= MAX_ERROR else 1


if __name__ == "__main__":
    sys.exit(main())
