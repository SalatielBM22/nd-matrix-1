#!/usr/bin/env python3
"""Synth knob to firmware word maps, checked on the real images (D490).

Three measurements, each written as a CSV of derived numbers (no firmware bytes):

* **recall**: boots the ARM with a factory program in the Store record (`arm_program_load`), hooks
  the cutoff sender `0xC01C56CC` and records the Q16.16 value cell the firmware itself hands it for
  synth layers A / B / C during the program recall, plus the strip words 0 (oscillator stage) and
  1 (filter stage) of ORG core 2. The stored knobs come from
  `cargo run --release -p nord-tools --bin synth_knob_dump -- DIR`.
* **oracle**: runs the ORG core 2 pass (`sharc-org`) for every cutoff knob 0..127 and reads the
  tangent coefficient `R` (all stages but the ladder) and the ladder position `DM(-30)`.
* **tables**: compares the two ARM stage tables of the image with the committed data.

    uv run --with unicorn --with capstone --with numpy python tools/synth_knob_words.py recall \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
        --eeprom target/oled/eeprom.bin --knobs knobs.tsv --jobs 4 --programs DIR NAME... \
        --csv docs/research/data/synth-knob-words-recall.csv
    NS4_ORG_IMAGE=DIR/core2_sram.bin python tools/synth_knob_words.py oracle \
        --csv docs/research/data/synth-knob-words-oracle.csv
    python tools/synth_knob_words.py tables target/fw_unpacked/bank0_CODE.bin

Note `docs/research/synth-knob-words.md`.
"""

from __future__ import annotations

import argparse
import csv
import io
import math
import struct
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# VERIFIED (`docs/research/synth-knob-laws.md` s3, `synth-cutoff-env-oracle.csv`).
KNOB_OFFSET = 52
KNOB0_HZ = 13.75
STAGE_RATE_HZ = 2 * 43_402.34375
R_CLIP = 1.99
# VERIFIED (run, `arm_synth_filter_probe.py`): the cutoff sender and the strip objects of synth
# layers A, B, C in the booted heap (`strip = layer + 0x68`).
CUTOFF_SENDER = 0xC01C56CC
LAYER_STRIP_OBJECTS = (0x90682CE8, 0x9068A0F8, 0x9068D438)
# VERIFIED (`synth-voice-control.md` s2): ORG core 2 strip of layer A / B / C.
LAYER_STRIPS = (0, 2, 4)
STRIP_BASE, STRIP_STRIDE = 0xE0000, 62
# VERIFIED (`synth-filter-type-map.md`, `synth-wave-stages.md`): ARM stage tables of the image
# (file offset in `bank0_CODE`, load address 0xC0000000).
FILTER_TABLE_OFFSET, FILTER_TABLE_LEN = 0x2F72F0, 7
WAVE_TABLE_OFFSET, WAVE_TABLE_LEN = 0x2FA050, 74
RECALL_HEADER = (
    "program,layer,filter_on,flt_type,cutoff_knob,res_knob,osc_mode,osc_type,category,wave,"
    "morph,cell_knob,stage_word1,stage_word0"
)
RECALL_LOAD_TICKS = 800


def signed(word: int) -> int:
    """Signed value of a 32-bit word."""
    word &= 0xFFFFFFFF
    return word - (1 << 32) if word & 0x80000000 else word


def index_of_word(word: int) -> float:
    """Cutoff index (semitones above 13.75 Hz) of common word 1: `word / 2^24 + 52`."""
    return signed(word) / float(1 << 24) + KNOB_OFFSET


def law_r(index: float) -> float:
    """`R = tan(pi fc / 2F)` of the index, `fc = 13.75 * 2^(index / 12)`, clipped at 1.99."""
    fc = KNOB0_HZ * 2.0 ** (index / 12.0)
    if fc >= STAGE_RATE_HZ / 2:
        return R_CLIP
    return min(math.tan(math.pi * fc / STAGE_RATE_HZ), R_CLIP)


def semitones_of_r(r: float, index: float) -> float:
    """Semitones between the cutoff of `r` and the law at `index` (0 when both sit on the clip)."""
    want = law_r(index)
    if want >= R_CLIP and r >= R_CLIP - 1e-3:
        return 0.0
    return 12.0 * math.log2(math.atan(r) / math.atan(want))


def law_residuals(rows: list[tuple[int, int, float]]) -> tuple[float, float]:
    """`(offset, max residual)` in semitones of `(knob, word, oracle_r)` rows against the law.

    The offset is the median; the synthetic harness adds a constant (`synth-filter-open-facts.md`
    s2), so the residual after it is the error of the slope and of the steep top words."""
    errs = sorted(semitones_of_r(r, index_of_word(w)) for _, w, r in rows if r < R_CLIP - 1e-3)
    offset = errs[len(errs) // 2]
    return offset, max(abs(e - offset) for e in errs)


def parse_knobs(text: str) -> dict[tuple[str, int], dict[str, str]]:
    """`{(program, layer): row}` of the `synth_knob_dump` TSV."""
    rows = csv.DictReader(io.StringIO(text), delimiter="\t")
    return {(r["program"], int(r["layer"])): r for r in rows}


def recall_rows(
    program: str, seen: dict[int, tuple[int, int, int]], knobs: dict[tuple[str, int], dict]
) -> list[list[str]]:
    """CSV rows of one recalled program. `seen[layer] = (cell, word1, word0)`."""
    out = []
    for layer, (cell, word1, word0) in sorted(seen.items()):
        k = knobs.get((program, layer))
        if k is None:  # layer not enabled in the file
            continue
        out.append(
            [program, str(layer)]
            + [k[c] for c in ("filter_on", "flt_type", "cutoff_knob", "res_knob", "osc_mode",
                              "osc_type", "category", "wave", "morph")]
            + [str((cell + 0x8000) >> 16), f"{word1:#010x}", f"{word0:#010x}"]
        )  # fmt: skip
    return out


def stage_table(code: bytes, offset: int, count: int) -> list[int]:
    """`count` little-endian stage addresses of an ARM table."""
    return list(struct.unpack_from(f"<{count}I", code, offset))


def recall_one(
    job: tuple[str, str, str, str],
) -> dict[int, tuple[int, int, int]]:  # pragma: no cover
    """Boot with one program and return `{layer: (cell, word1, word0)}`."""
    import arm_dsp_capture as cap
    import arm_keydown as kd
    import arm_program_load as apl
    import arm_screens as sc
    import unicorn

    code, sram, eeprom, program = job
    path = Path(program)
    session = sc.Session(Path(code), Path(sram))
    session.load_eeproms(
        apl.build_image(Path(eeprom).read_bytes(), path.read_bytes(), path.stem[:23])
    )
    kd.install_board_present(session.emu)
    emu = session.emu
    cells: dict[int, int] = {}

    def on_cutoff(_uc, _address, _size, _data) -> None:  # noqa: ANN001
        if emu.reg(0) in LAYER_STRIP_OBJECTS:  # the last call wins: the recall follows the init
            cells[LAYER_STRIP_OBJECTS.index(emu.reg(0))] = emu.read32(emu.reg(1))

    emu.uc.hook_add(unicorn.UC_HOOK_CODE, on_cutoff, begin=CUTOFF_SENDER, end=CUTOFF_SENDER)
    session.boot()
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    emu.install_dsp_ports()
    words: dict[int, int] = {}
    for line in cap.run_phase(rig, RECALL_LOAD_TICKS, "load"):
        row = cap.parse_row(line)
        if row["chip"] == "ORG" and row["path"] == 2:
            words[row["dm"]] = row["w2"]
    return {
        layer: (cell, *(words.get(STRIP_BASE + STRIP_STRIDE * LAYER_STRIPS[layer] + w, 0)
                        for w in (1, 0)))
        for layer, cell in cells.items()
    }  # fmt: skip


def write_csv(path: Path, header: str, rows: list[list[str]]) -> None:
    path.write_text(header + "\n" + "".join(",".join(r) + "\n" for r in rows), encoding="utf-8")


def cmd_recall(ns: argparse.Namespace) -> int:  # pragma: no cover - needs local firmware
    knobs = parse_knobs(ns.knobs.read_text(encoding="utf-8"))
    jobs = [
        (str(ns.code), str(ns.sram), str(ns.eeprom), str(ns.programs / f"{n}.ns4p"))
        for n in ns.names
    ]
    with ProcessPoolExecutor(ns.jobs) as pool:
        results = list(pool.map(recall_one, jobs))
    pairs = zip(ns.names, results, strict=True)
    rows = [r for n, seen in pairs for r in recall_rows(n, seen, knobs)]
    write_csv(ns.csv, RECALL_HEADER, rows)
    bad = [r for r in rows if r[4] != r[11]]
    print(f"{len(ns.names)} programs, {len(rows)} layers, {len(bad)} cell mismatches")
    return 0


def cmd_oracle(ns: argparse.Namespace) -> int:  # pragma: no cover - needs local firmware
    import synth_adr_oracle as adr
    import synth_cutoff_note_probe as probe
    import synth_filter_ladder_strip as ladder

    org, image = adr.default_paths()
    rows, law = [], []
    for knob in range(128):
        word = probe.knob_word(knob)
        out = adr.run_script(
            org, image, probe.PASSES, msgs=[(0, 3, word), (0, 0x2E9, word), (0, 38, 0)],
            pre={adr.CONTROLLER: probe.voice_word(60)}, bufs=[f"{adr.R_WORDS:#x}:2:f32"],
        )  # fmt: skip
        r = adr.u2f(out[(probe.PASSES - 1, 0)][1])
        pos = adr.u2f(ladder.oracle_case(org, image, word)["lanes"][0]["r"])
        law.append((knob, word, r))
        rows.append([str(knob), f"{word:#010x}", f"{r:.8g}", f"{pos:.8g}"])
    write_csv(ns.csv, "knob,common_word1,r,ladder_position", rows)
    offset, worst = law_residuals(law)
    print(f"R: constant offset {offset * 100:.2f} cent, max residual {worst * 100:.2f} cent")
    return 0


def cmd_tables(ns: argparse.Namespace) -> int:  # pragma: no cover - needs local firmware
    code = ns.code.read_bytes()
    filters = stage_table(code, FILTER_TABLE_OFFSET, FILTER_TABLE_LEN)
    waves = stage_table(code, WAVE_TABLE_OFFSET, WAVE_TABLE_LEN)
    print("filter", " ".join(f"{a:06x}" for a in filters))
    data = Path(__file__).resolve().parent.parent / "docs/research/data/synth-wave-types.csv"
    bad = 0
    for row in csv.DictReader(data.read_text(encoding="utf-8").splitlines()):
        bad += (waves[int(row["type"])] & 0xFFFFFF) != int(row["stage"], 16)
    print(f"wave table: {bad} rows differ from synth-wave-types.csv")
    return int(bad > 0)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("recall")
    r.add_argument("code", type=Path)
    r.add_argument("sram", type=Path)
    r.add_argument("--eeprom", type=Path, required=True)
    r.add_argument("--knobs", type=Path, required=True)
    r.add_argument("--programs", type=Path, required=True)
    r.add_argument("names", nargs="+")
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument("--csv", type=Path, required=True)
    o = sub.add_parser("oracle")
    o.add_argument("--csv", type=Path, required=True)
    t = sub.add_parser("tables")
    t.add_argument("code", type=Path)
    ns = ap.parse_args(argv)
    return {"recall": cmd_recall, "oracle": cmd_oracle, "tables": cmd_tables}[ns.cmd](ns)


if __name__ == "__main__":
    sys.exit(main())
