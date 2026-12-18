#!/usr/bin/env python3
"""Ablation of the firmware WAVE bank (D127) against the PNO core 2 voice window of the LLE.

For each program it renders the native core twice with `ns4 render-patch` (key 60, velocity 100):
`--no-synth-wave-bank` (the placeholder, today's default without `NS4_WAVE_TABLES`) and
`--synth-wave-tables <OS update file>` (the firmware bank, the flip candidate), then compares each
render with the `PNO2_tap.f32` capture of the same program (`tools/arm_dsp_live.py --capture-tap`)
using `tools/lle_band_compare.compare_spectra`: 2-20 kHz power share difference and the level-free
third-octave shape error. A program whose two renders are byte-identical is reported as unchanged
and left out of the aggregate (the flag does not reach it).

    uv run python tools/wave_bank_ablation.py --ns4 target/release/ns4.exe \
        --tables "<Update Nord Stage 4 OS v1.66.exe>" --programs "<factory_programs/Program>" \
        --taps <dir with one <ProgramNameWithoutSpaces>/PNO2_tap.f32 per program> --work <scratch>

Provenance: EMPIRICAL (measurement script). Numbers only; no audio or firmware bytes are kept.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

import lle_band_compare as lbc
from wav_stats import read_wav

# (bank folder, program) of the 10 factory programs whose ARM stream uploads a wavetable to the L2
# window (docs/research/wavetable-window-scale.md s1); the first 7 have a WAVETABLE layer, the
# last 3 are SUPER 2..4 (the bank should not reach them; the tool reports whether the render moves).
# Two arms whose 2-20 kHz and shape scores both differ by less than this (dB) do not discriminate.
TIE_DB = 0.1

PROGRAMS = (
    ("D", "Broken Chip"),
    ("F", "90s Organ"),
    ("F", "Dreamy Syn Tines"),
    ("D", "Calling Whl"),
    ("F", "Gravity Whl"),
    ("F", "Shiny Synth Keys"),
    ("D", "70s CP Strings"),
    ("C", "Dance Lead"),
    ("D", "Super Org Punch"),
    ("F", "Scream Lead AT"),
)


# The capture folder of a program is its name without spaces; Dance Lead was captured as `dl`.
TAP_ALIASES = {"Dance Lead": "dl"}


def tap_dir_name(program: str) -> str:
    """Folder name of a program's capture under `--taps`."""
    return TAP_ALIASES.get(program, program.replace(" ", ""))


def render(ns4: str, prog: Path, flags: list[str], wav: Path) -> None:
    """One `ns4 render-patch` at key 60, velocity 100, 24000 frames, held 12000."""
    cmd = [ns4, "render-patch", str(prog), "--note", "60", "--velocity", "100"]
    cmd += ["--frames", "24000", "--hold", "12000", *flags, "--wav", str(wav)]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f"ns4 render-patch failed for {prog}:\n{r.stderr}")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:16]


def compare(wav: Path, tap: Path, name: str) -> dict:
    """`compare_spectra` of one native WAV against the program's PNO2 tap."""
    x, rate = read_wav(wav.read_bytes())
    lle, lle_rate = lbc.load_lle_audio(tap, "pno2")
    return lbc.compare_spectra(name, x.mean(axis=1), rate, lle, lle_rate)


def metrics(res: dict) -> tuple[float, float] | None:
    """(abs 2-20 kHz share difference, shape error) in dB, or None if silent or no shape."""
    if res.get("silent") or res["shape"]["mean_abs_db"] is None:
        return None
    return abs(res["treble_diff_db"]), float(res["shape"]["mean_abs_db"])


def mean(xs: list[float]) -> float:
    return sum(xs) / len(xs) if xs else 0.0


def is_tie(a: tuple[float, float], b: tuple[float, float]) -> bool:
    """True when both scores of the two arms are within `TIE_DB` of each other."""
    return abs(a[0] - b[0]) < TIE_DB and abs(a[1] - b[1]) < TIE_DB


def summarize(rows: list[dict]) -> dict:
    """Aggregate over programs the flag changes, that sound in both renders and score differently.

    A program whose two arms score the same (the bank barely moves the render, Calling Whl) does
    not discriminate and is left out.

    Each row has `changed`, `placeholder` and `bank` (the `metrics` tuples or None). Direction is
    counted per program on the shape error, which is level free.
    """
    sel = [
        r
        for r in rows
        if r["changed"]
        and r["placeholder"]
        and r["bank"]
        and not is_tie(r["placeholder"], r["bank"])
    ]
    tr_p = mean([r["placeholder"][0] for r in sel])
    tr_b = mean([r["bank"][0] for r in sel])
    sh_p = mean([r["placeholder"][1] for r in sel])
    sh_b = mean([r["bank"][1] for r in sel])
    return {
        "programs": len(sel),
        "treble_placeholder": tr_p,
        "treble_bank": tr_b,
        "shape_placeholder": sh_p,
        "shape_bank": sh_b,
        "shape_closer": sum(1 for r in sel if r["bank"][1] < r["placeholder"][1]),
        "treble_closer": sum(1 for r in sel if r["bank"][0] < r["placeholder"][0]),
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--ns4", required=True)
    ap.add_argument("--tables", required=True, help="OS update file (the NS4_WAVE_TABLES value)")
    ap.add_argument("--programs", type=Path, required=True, help="factory_programs/Program")
    ap.add_argument("--taps", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--only", action="append", default=[], help="program name; repeat")
    ns = ap.parse_args(argv)
    unknown = set(ns.only) - {n for _, n in PROGRAMS}
    if unknown:
        ap.error(f"unknown program(s) in --only: {sorted(unknown)}")
    ns.work.mkdir(parents=True, exist_ok=True)
    rows = []
    print("program | wav same | placeholder: 2-20k, shape | bank: 2-20k, shape")
    for bank_dir, name in PROGRAMS:
        prog = ns.programs / f"Bank {bank_dir}" / f"{name}.ns4p"
        tap = ns.taps / tap_dir_name(name) / "PNO2_tap.f32"
        if ns.only and name not in ns.only:
            continue
        if not tap.exists():
            ap.error(f"missing capture {tap}")
        wav_p, wav_b = (
            ns.work / f"{tap_dir_name(name)}_ph.wav",
            ns.work / f"{tap_dir_name(name)}_fw.wav",
        )
        render(ns.ns4, prog, ["--no-synth-wave-bank"], wav_p)
        render(ns.ns4, prog, ["--synth-wave-tables", ns.tables], wav_b)
        mp, mb = metrics(compare(wav_p, tap, name)), metrics(compare(wav_b, tap, name))
        row = {
            "program": name,
            "changed": digest(wav_p) != digest(wav_b),
            "placeholder": mp,
            "bank": mb,
        }
        rows.append(row)
        fmt = lambda m: "silent" if m is None else f"{m[0]:.1f}, {m[1]:.1f}"  # noqa: E731
        print(f"{name} | {'no' if row['changed'] else 'yes'} | {fmt(mp)} | {fmt(mb)}")
    agg = summarize(rows)
    print(json.dumps(agg, indent=1))
    if ns.out:
        ns.out.write_text(
            json.dumps({"rows": rows, "aggregate": agg}, indent=1) + "\n", encoding="utf-8"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
