"""Organ against piano level balance, native against the LLE organ lane (OQ24, D22, D113).

For each factory program that has an organ section, this renders the organ section alone and the
piano section alone (the same file with only the scene I section bits of `section_enable_i`
changed, byte 83 bits 1 to 3) at note 60 velocity 100 through `ns4 render-patch`, and reports the
organ-minus-piano level in dB for the native default, `--organ-level legacy`, `--organ-level chain`
and `--firmware-piano-chain`. The organ lane of the firmware is measured by `lle_golden`
(`pno-key`, the recipe of `tools/organ_level_census.py`). Levels follow the convention of
`tools/compare_core_lle.py` (mono mix, RMS over 0.0875 to 0.2375 s after the first sound).

    python tools/organ_piano_balance.py --ns4 NS4.exe --lle LLE_GOLDEN.exe --lle-dir DIR \
        --base-eeprom DIR/arm/eeprom.bin --programs-root factory_programs --work WORK \
        --json out.json [--skip-lle] [--only SUBSTRING]

The LLE does not voice the piano (the SMP chip and sample library are not modelled in
`lle_golden`), so the firmware-side piano level is the native render with
`--firmware-piano-chain`, which equals the verified SMP-to-DAC arithmetic by construction
(`docs/research/piano-bus-scale-end-to-end.md`). That is a composition, not a co-simulated run.

Provenance: EMPIRICAL (measurement script, no constant from the firmware). The bit layout of
byte 83 is EMPIRICAL: found by diffing `ns4 convert` outputs of `section_enable_i` 0 to 7 and
checked on every program the script touches (`check_sections`).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
from pathlib import Path

from organ_level_census import (
    DAC_OFFSET_DB,
    SWELL_BOOT_DB,
    TONE_SOURCE,
    _run,
    engine_of,
    held_rms_db,
)

#: File offset of the byte that carries `section_enable_i` in bits 1 to 3. EMPIRICAL.
SECTION_BYTE = 83
#: `section_enable_i` bit for each section (scene I): organ 4, piano 2, synth 1. EMPIRICAL
#: (B3 Old Forest renders: 4 sounds as the organ, 2 as the piano, 1 is silent).
ORGAN_BIT, PIANO_BIT = 4, 2
#: Delta columns (dB) that `summarize` aggregates.
DELTA_COLUMNS = (
    "def",  # native defaults: organ minus piano
    "legacy",  # organ legacy law, piano default
    "chain",  # organ chain law (+ tone source), piano default
    "chain_pchain",  # organ chain law, piano `--firmware-piano-chain`
    "lle_pchain",  # LLE organ lane (host, DAC terms, swell removed), piano chain
    "def_minus_lle",  # native default organ minus LLE organ lane, no piano involved
    "chain_minus_lle",
    "def_nofx",  # default organ with the organ FX off, minus piano default
    "chain_pchain_nofx",  # chain organ with the organ FX off, minus piano chain
    "def_err",  # def_nofx minus the firmware balance (lle_pchain): like-for-like error
    "chain_err",  # chain_pchain_nofx minus lle_pchain
)


def section_bits(data: bytes) -> int:
    """`section_enable_i` of a program file (bits 1 to 3 of `SECTION_BYTE`)."""
    return (data[SECTION_BYTE] >> 1) & 0b111


def with_sections(data: bytes, bits: int) -> bytes:
    """The program with `section_enable_i` set to `bits` (0 to 7); the other bits stay."""
    if not 0 <= bits <= 7:
        raise ValueError(f"section bits out of range: {bits}")
    out = bytearray(data)
    out[SECTION_BYTE] = (out[SECTION_BYTE] & ~0b1110) | (bits << 1)
    return bytes(out)


def check_sections(data: bytes, inspect_json: dict) -> None:
    """Fail when byte 83 disagrees with the decoded `section_enable_i` (wrong layout)."""
    want = inspect_json["global"]["section_enable_i"]
    if section_bits(data) != want:
        raise ValueError(f"byte {SECTION_BYTE} bits give {section_bits(data)}, decode says {want}")


def delta(a: float | None, b: float | None) -> float | None:
    """`a - b` in dB, None when either operand is missing."""
    return None if a is None or b is None else a - b


def add_deltas(row: dict) -> dict:
    """Fill the organ-minus-piano and native-minus-LLE columns that have both operands."""
    row["def"] = delta(row.get("organ_def"), row.get("piano_def"))
    row["legacy"] = delta(row.get("organ_legacy"), row.get("piano_def"))
    row["chain"] = delta(row.get("organ_chain"), row.get("piano_def"))
    row["chain_pchain"] = delta(row.get("organ_chain"), row.get("piano_chain"))
    # The LLE lane carries the boot swell word (pedal 100, 4.154 dB under the neutral swell the
    # native chain law uses): add it back to compare at the neutral swell.
    lle = row.get("host_dac")
    row["lle_organ"] = None if lle is None else lle + SWELL_BOOT_DB
    row["lle_pchain"] = delta(row["lle_organ"], row.get("piano_chain"))
    # Error columns: the LLE lane is taken before the program FX, so the organ operand is the
    # `--organ-fx off` render (the piano keeps its program FX, no flag removes them).
    row["def_nofx"] = delta(row.get("organ_def_nofx"), row.get("piano_def"))
    row["chain_pchain_nofx"] = delta(row.get("organ_chain_nofx"), row.get("piano_chain"))
    row["def_err"] = delta(row["def_nofx"], row["lle_pchain"])
    row["chain_err"] = delta(row["chain_pchain_nofx"], row["lle_pchain"])
    row["def_minus_lle"] = delta(row.get("organ_def_nofx"), row.get("lle_organ"))
    row["chain_minus_lle"] = delta(row.get("organ_chain_nofx"), row.get("lle_organ"))
    return row


def summarize(rows: list[dict]) -> dict:
    """Mean, median, sd and n of each delta column over the rows that have it."""
    out = {}
    for col in DELTA_COLUMNS:
        vals = [r[col] for r in rows if r.get(col) is not None]
        out[col] = (
            {
                "n": len(vals),
                "mean": statistics.fmean(vals),
                "median": statistics.median(vals),
                "sd": statistics.pstdev(vals),
            }
            if vals
            else {"n": 0, "mean": None, "median": None, "sd": None}
        )
    return out


def _native(ns4: Path, prog: Path, wav: Path, extra: list[str]) -> float | None:
    cmd = [str(ns4), "render-patch", str(prog), "--note", "60", "--velocity", "100"]
    cmd += ["--frames", "24000", "--hold", "12000", *extra, "--wav", str(wav)]
    _run(cmd)
    return held_rms_db(wav.read_bytes())


def organ_programs(rows_json: list[dict]) -> list[str]:
    """Entries whose scene I section mask has the organ bit and an enabled organ layer."""
    return [
        r["entry"] for r in rows_json if r["sei"] & ORGAN_BIT and (r["organ_a"] or r["organ_b"])
    ]


def list_programs(ns4: Path, root: Path) -> list[dict]:
    """One record per factory program: entry, section bits and enabled layers."""
    out = []
    for f in sorted((root / "Program").glob("*/*.ns4p")):
        d = json.loads(
            subprocess.run(
                [str(ns4), "inspect", str(f), "--json"], check=True, capture_output=True
            ).stdout
        )
        out.append(
            {
                "entry": f.relative_to(root).as_posix(),
                "sei": d["global"]["section_enable_i"],
                "organ_a": d["organ"]["layer_a_enabled"],
                "organ_b": d["organ"]["layer_b_enabled"],
                "piano_a": d["piano"]["layer_a"]["enabled"],
                "piano_b": d["piano"]["layer_b"]["enabled"],
            }
        )
    return out


def lle_lane(prog: Path, work: Path, args: argparse.Namespace) -> float | None:
    """Host level of the LLE for the program's organ (DAC terms), None when it stays silent."""
    outdir = work / "out"
    shutil.rmtree(outdir, ignore_errors=True)  # a failed run must not read an old WAV
    _run(
        [
            sys.executable,
            str(Path(__file__).with_name("make_program_eeprom.py")),
            str(args.base_eeprom),
            str(prog),
            str(args.lle_dir / "arm" / "eeprom-organ.bin"),
        ]
    )
    env = dict(
        os.environ,
        NS4_LLE_FX_INSTALL="1000,25",
        NS4_LLE_FIR_ACCEL="1",
        NS4_LLE_CORE_ALIAS="pno1:pno2",
        NS4_LLE_STRIP_TX="pno2:c0000:fx1:2",
    )
    cmd = [str(args.lle), "--dir", str(args.lle_dir), "--scenario", "pno-key"]
    cmd += ["--ticks", "9000", "--wav", str(outdir)]
    _run(cmd, env, check=False)  # exits 1 without a golden pin; the WAVs are the result
    host = next(outdir.glob("*_fx1.wav"), None)
    x = held_rms_db(host.read_bytes()) if host else None
    return None if x is None else x + DAC_OFFSET_DB


def measure(entry: str, args: argparse.Namespace) -> dict:
    """Render organ-only and piano-only variants of one program and return the row."""
    src = args.programs_root / entry
    data = src.read_bytes()
    info = json.loads(
        subprocess.run(
            [str(args.ns4), "inspect", str(src), "--json"], check=True, capture_output=True
        ).stdout
    )
    check_sections(data, info)
    eng = engine_of(info)
    work = args.work / Path(entry).stem.replace(" ", "_")
    work.mkdir(parents=True, exist_ok=True)
    organ, piano = work / "organ.ns4p", work / "piano.ns4p"
    organ.write_bytes(with_sections(data, ORGAN_BIT))
    piano.write_bytes(with_sections(data, PIANO_BIT))
    nofx = work / "organ_nofx.ns4p"
    _run([str(args.ns4), "store-program", str(organ), str(nofx), "--organ-fx", "off"])
    nofx.write_bytes(with_sections(nofx.read_bytes(), ORGAN_BIT))
    tone = TONE_SOURCE.get(eng)
    tone_args = ["--tone-source", tone] if tone else []
    chain = [*tone_args, "--organ-level", "chain"]
    row: dict = {"entry": entry, "engine": eng, "sei": info["global"]["section_enable_i"]}
    ns4 = args.ns4
    row["organ_def"] = _native(ns4, organ, work / "o_def.wav", [])
    row["organ_legacy"] = _native(ns4, organ, work / "o_legacy.wav", ["--organ-level", "legacy"])
    row["organ_chain"] = _native(ns4, organ, work / "o_chain.wav", chain)
    row["organ_def_nofx"] = _native(ns4, nofx, work / "o_def_nofx.wav", [])
    row["organ_chain_nofx"] = _native(ns4, nofx, work / "o_chain_nofx.wav", chain)
    row["piano_def"] = _native(ns4, piano, work / "p_def.wav", [])
    row["piano_chain"] = _native(ns4, piano, work / "p_chain.wav", ["--firmware-piano-chain"])
    row["host_dac"] = None if args.skip_lle else lle_lane(organ, work, args)
    return add_deltas(row)


#: Chords and velocities of `sweep`. The organ ignores velocity, the piano does not.
SWEEP_NOTES = ("60", "48,60,64,67,72")
SWEEP_VELOCITIES = (40, 70, 100, 127)


def sweep_row(
    notes: str, vel: int, organ: float | None, piano: float | None, chain: float | None
) -> dict:
    """One sweep row: native default organ and piano levels and the organ-minus-piano balance."""
    return {
        "notes": notes,
        "velocity": vel,
        "organ_def": organ,
        "piano_def": piano,
        "piano_chain": chain,
        "def_balance": delta(organ, piano),
    }


def sweep(stems: list[str], args: argparse.Namespace) -> list[dict]:
    """Chord and velocity sweep on the organ-only and piano-only files `measure` already wrote."""
    rows = []
    for stem in stems:
        organ, piano = args.work / stem / "organ.ns4p", args.work / stem / "piano.ns4p"
        for notes in SWEEP_NOTES:
            for vel in SWEEP_VELOCITIES:
                extra = ["--notes", notes, "--velocity", str(vel)]
                out = {}
                for key, prog, flags in (
                    ("organ", organ, []),
                    ("piano", piano, []),
                    ("chain", piano, ["--firmware-piano-chain"]),
                ):
                    wav = args.work / stem / f"sweep_{key}.wav"
                    cmd = [str(args.ns4), "render-patch", str(prog), *extra, "--frames", "24000"]
                    _run([*cmd, "--hold", "12000", *flags, "--wav", str(wav)])
                    out[key] = held_rms_db(wav.read_bytes())
                rows.append(
                    {
                        "program": stem,
                        **sweep_row(notes, vel, out["organ"], out["piano"], out["chain"]),
                    }
                )
                print(json.dumps(rows[-1]), flush=True)
    return rows


def cache_key(args: argparse.Namespace) -> dict:
    """Identity of a program listing: the bank root and the `ns4` build (path, mtime)."""
    return {
        "root": str(args.programs_root.resolve()),
        "ns4": str(args.ns4),
        "ns4_mtime": args.ns4.stat().st_mtime,
    }


def load_listing(cache: Path, args: argparse.Namespace) -> list[dict]:
    """The cached program listing when its key matches, else a fresh one (rewritten)."""
    key = cache_key(args)
    if cache.exists():
        cached = json.loads(cache.read_text(encoding="utf-8"))
        # an older version saved a bare list: that is a cache miss, not a crash
        if isinstance(cached, dict) and cached.get("key") == key:
            return cached["programs"]
    listing = list_programs(args.ns4, args.programs_root)
    cache.write_text(json.dumps({"key": key, "programs": listing}), encoding="utf-8")
    return listing


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--ns4", type=Path, required=True)
    ap.add_argument("--lle", type=Path, required=True)
    ap.add_argument("--lle-dir", type=Path, required=True)
    ap.add_argument("--base-eeprom", type=Path, required=True)
    ap.add_argument("--programs-root", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--skip-lle", action="store_true")
    ap.add_argument("--only", help="substring filter on the entry name")
    ap.add_argument("--json", type=Path)
    ap.add_argument("--sweep", help="comma list of work stems (e.g. B3_Old_Forest): run `sweep`")
    args = ap.parse_args(argv)
    if args.sweep:
        rows = sweep(args.sweep.split(","), args)
        if args.json:
            args.json.write_text(json.dumps(rows, indent=1), encoding="utf-8")
        return 0
    args.work.mkdir(parents=True, exist_ok=True)
    cache = args.work / "programs.json"  # `ns4 inspect` of all 384 programs takes minutes
    listing = load_listing(cache, args)
    entries = organ_programs(listing)
    rows = []
    for entry in entries:
        if args.only and args.only not in entry:
            continue
        try:
            rows.append(measure(entry, args))
        except (subprocess.CalledProcessError, OSError, ValueError, KeyError) as exc:
            rows.append({"entry": entry, "engine": "failed", "error": str(exc)[:200]})
        print(json.dumps(rows[-1]), flush=True)
    good = [r for r in rows if r["engine"] != "failed"]
    by_engine = {
        e: summarize([r for r in good if r["engine"] == e])
        for e in sorted({r["engine"] for r in good})
    }
    result = {"rows": rows, "all": summarize(good), "by_engine": by_engine}
    if args.json:
        args.json.write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(json.dumps(result["all"], indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
