#!/usr/bin/env python3
"""OQ20 measurements M2 and M3: LLE piano level across velocities and without SMP_BUS_TAP.

Drives `lle_golden --scenario smp-key` (with `SMP_BUS_TAP` at velocities 32, 64, 100, 127 for M2,
and with `NS4_LLE_SMP_NO_BUS_TAP=1` for M3) and `ns4 render-patch` (native default and
`--piano-slew-fw`) on the same program (Astoria Grand, note 60), then compares held RMS and peak
using `compare_core_lle` conventions.

    uv run python tools/piano_oq20_velocities.py --world C:/tmp/census/piano \
        --backup "<path>/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
        --bin target/ci1100/release --work C:/tmp/oq20-vel --out C:/tmp/oq20-vel/summary.json

Firmware images, programs and WAVs stay in `--work` (git-ignored scratch, D20, D128).
Provenance: EMPIRICAL (measurement script). `TICKS_PER_S` is ASSUMED (golden-audio.md s1).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
from pathlib import Path

import compare_core_lle as cc
import numpy as np
from wav_stats import read_wav

#: ARM ticks per golden run (VERIFIED: matches `lle_parity_lanes.py` `piano` row and
#: `docs/research/lle-parity-census.md` s2; checked by running `lle_golden --scenario smp-key`).
TICKS = 6000
#: ARM ticks per second of virtual time (ASSUMED: golden harness convention,
#: `docs/research/golden-audio.md` s1; unverified against hardware timer).
TICKS_PER_S = 24000.0
#: MIDI note C4 played in `smp-key` (VERIFIED: `SCENARIOS` in
#: `crates/nord-lle/src/golden/scenario.rs`).
NOTE = 60
#: Fundamental frequency of MIDI note 60 in Hz, 440 * 2^(-9/12) (VERIFIED: equal temperament;
#: matches `lle_parity_lanes.py` `piano` row).
F0 = 261.6256
#: MIDI velocities swept for OQ20 measurement M2 (EMPIRICAL: four-point sweep requested by
#: `docs/research/piano-oq20-lle-gap.md` s3; covers pp/mp/f/ff).
VELOCITIES = (32, 64, 100, 127)
#: Factory program entry in v1.66 `.ns4b` (VERIFIED: `lle_parity_lanes.py` and `ns4 render-patch`
#: run in `docs/research/piano-oq20-lle-velocities.md`).
ENTRY = "Program/Bank A/Astoria Grand.ns4p"


def note_times_s(ticks: int = TICKS) -> tuple[float, float]:
    """(note on, note off) in seconds of the LLE file: 1/8 and 5/8 of the run."""
    return ticks / 8 / TICKS_PER_S, ticks * 5 / 8 / TICKS_PER_S


def linear_slope_db_per_vel(velocities: list[int], levels_db: list[float]) -> float | None:
    """Ordinary least-squares slope in dB per MIDI velocity unit."""
    if len(velocities) < 2 or len(velocities) != len(levels_db):
        return None
    x = np.asarray(velocities, dtype=float)
    y = np.asarray(levels_db, dtype=float)
    dx = x - x.mean()
    denom = float((dx * dx).sum())
    if denom == 0.0:
        return None
    return float((dx * (y - y.mean())).sum() / denom)


def held_stats(wav_path: Path, rate_override: float | None = None) -> dict[str, float]:
    """Peak and RMS dBFS of a mono-mixed WAV over its non-silent active window."""
    audio, hdr_rate = read_wav(wav_path.read_bytes())
    mono = cc.to_mono(audio)
    rate = float(rate_override if rate_override is not None else hdr_rate)
    peak = float(np.abs(mono).max()) if len(mono) else 0.0
    rms_all = float(np.sqrt((mono**2).mean())) if len(mono) else 0.0
    nz = int((mono != 0.0).sum())
    return {
        "frames": float(len(mono)),
        "nonzero": float(nz),
        "rate_hz": rate,
        "peak_db": cc.db(peak),
        "rms_all_db": cc.db(rms_all),
    }


def compare_pair(core_wav: Path, lle_wav: Path, ticks: int = TICKS) -> dict[str, float]:
    """Held RMS and peak from `compare_core_lle.compare` (diff = LLE - native)."""
    on, off = note_times_s(ticks)
    core_off = min(0.25, off - on)
    ca, cr = read_wav(core_wav.read_bytes())
    la, lr = read_wav(lle_wav.read_bytes())
    rep = cc.compare(
        cc.to_mono(ca),
        cc.to_mono(la),
        lle_rate=float(lr),
        core_rate=int(cr),
        lle_on=on,
        core_off=core_off,
        lle_off=off,
        f0=F0,
    )
    out: dict[str, float] = {
        "core_peak_db": float(rep["core"]["peak_db"]),
        "lle_peak_db": float(rep["lle"]["peak_db"]),
        "core_all_rms_db": float(rep["core"]["rms_db"]),
        "lle_all_rms_db": float(rep["lle"]["rms_db"]),
    }
    if "held" in rep:
        h = rep["held"]
        out["held_s"] = float(h["seconds"])
        out["core_rms_db"] = float(h["core_rms_db"])
        out["lle_rms_db"] = float(h["lle_rms_db"])
        out["diff_rms_db"] = float(h["diff_rms_db"])
        out["diff_high_db"] = float(h["bands_diff_db"]["high"])
    else:
        out["core_rms_db"] = float(rep["core"]["rms_db"])
        out["lle_rms_db"] = float(rep["lle"]["rms_db"])
        out["diff_rms_db"] = float(rep["lle"]["rms_db"] - rep["core"]["rms_db"])
        if "bands_db" in rep:
            out["diff_high_db"] = float(rep["bands_db"]["high"]["diff"])
    return out


def golden_cmd(
    bin_dir: Path, world: Path, ticks: int, velocity: int, wav_dir: Path, pins: Path
) -> list[str]:
    return [
        str(bin_dir / "lle_golden"),
        "--dir",
        str(world),
        "--scenario",
        "smp-key",
        "--ticks",
        str(ticks),
        "--velocity",
        str(velocity),
        "--pins",
        str(pins),
        "--write",
        "--wav",
        str(wav_dir),
    ]


def native_cmd(
    bin_dir: Path,
    backup: Path,
    out: Path,
    velocity: int,
    extra_flags: list[str],
    ticks: int = TICKS,
) -> list[str]:
    on, off = note_times_s(ticks)
    hold_frames = int(round((off - on) * cc.COMMON_RATE))
    return [
        str(bin_dir / "ns4"),
        "render-patch",
        ENTRY,
        "--backup",
        str(backup),
        "--note",
        str(NOTE),
        "--velocity",
        str(velocity),
        "--frames",
        "24000",
        "--hold",
        str(hold_frames),
        *extra_flags,
        "--wav",
        str(out),
    ]


def fresh_dir(path: Path) -> None:
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)


def run_all(args: argparse.Namespace) -> dict:
    args.work.mkdir(parents=True, exist_ok=True)
    m2_rows = []
    for vel in args.velocities:
        wav_dir = args.work / f"lle_v{vel}"
        fresh_dir(wav_dir)
        pins = args.work / f"pins_v{vel}.txt"
        log = args.work / f"lle_v{vel}.log"
        cmd = golden_cmd(args.bin, args.world, args.ticks, vel, wav_dir, pins)
        with log.open("w") as fh:
            subprocess.run(cmd, check=True, stdout=fh, stderr=subprocess.STDOUT)

        nat_def = args.work / f"nat_def_v{vel}.wav"
        nat_slew = args.work / f"nat_slew_v{vel}.wav"
        subprocess.run(native_cmd(args.bin, args.backup, nat_def, vel, [], args.ticks), check=True)
        subprocess.run(
            native_cmd(args.bin, args.backup, nat_slew, vel, ["--piano-slew-fw"], args.ticks),
            check=True,
        )

        host_wav = wav_dir / f"smp-key_{args.ticks}.wav"
        smp_wav = wav_dir / f"smp-key_{args.ticks}_smp.wav"
        row: dict = {
            "velocity": vel,
            "host_vs_def": compare_pair(nat_def, host_wav, args.ticks),
            "host_vs_slew": compare_pair(nat_slew, host_wav, args.ticks),
        }
        if smp_wav.exists():
            row["smp_vs_def"] = compare_pair(nat_def, smp_wav, args.ticks)
            row["smp_vs_slew"] = compare_pair(nat_slew, smp_wav, args.ticks)
        m2_rows.append(row)

    # M3: no SMP_BUS_TAP at velocity 100
    m3_dir = args.work / "lle_m3_notap_v100"
    fresh_dir(m3_dir)
    m3_pins = args.work / "pins_m3_notap_v100.txt"
    m3_log = args.work / "lle_m3_notap_v100.log"
    env = dict(os.environ, NS4_LLE_SMP_NO_BUS_TAP="1")
    with m3_log.open("w") as fh:
        subprocess.run(
            golden_cmd(args.bin, args.world, args.ticks, 100, m3_dir, m3_pins),
            check=True,
            stdout=fh,
            stderr=subprocess.STDOUT,
            env=env,
        )
    m3_host = m3_dir / f"smp-key_{args.ticks}.wav"
    m3_smp = m3_dir / f"smp-key_{args.ticks}_smp.wav"
    m3: dict = {
        "velocity": 100,
        "host_stats": held_stats(m3_host, cc.LLE_RATE),
        "smp_present": m3_smp.exists(),
    }
    if m3_smp.exists():
        m3["smp_stats"] = held_stats(m3_smp, cc.LLE_RATE)
    m3["log_tail"] = m3_log.read_text(errors="replace").strip().splitlines()

    vels = [r["velocity"] for r in m2_rows]
    slopes = {
        "lle_host": linear_slope_db_per_vel(
            vels, [r["host_vs_def"]["lle_rms_db"] for r in m2_rows]
        ),
        "lle_smp": linear_slope_db_per_vel(
            vels, [r["smp_vs_def"]["lle_rms_db"] for r in m2_rows if "smp_vs_def" in r]
        ),
        "native_default": linear_slope_db_per_vel(
            vels, [r["host_vs_def"]["core_rms_db"] for r in m2_rows]
        ),
        "native_slew_fw": linear_slope_db_per_vel(
            vels, [r["host_vs_slew"]["core_rms_db"] for r in m2_rows]
        ),
    }
    return {
        "entry": ENTRY,
        "note": NOTE,
        "ticks": args.ticks,
        "m2": m2_rows,
        "slopes": slopes,
        "m3": m3,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--world", type=Path, required=True, help="golden world dir for Astoria Grand")
    ap.add_argument("--backup", type=Path, required=True, help="factory .ns4b backup path")
    ap.add_argument(
        "--bin", type=Path, required=True, help="release bin dir with lle_golden and ns4"
    )
    ap.add_argument("--work", type=Path, required=True, help="scratch directory for WAVs and logs")
    ap.add_argument("--out", type=Path, required=True, help="output JSON summary path")
    ap.add_argument("--ticks", type=int, default=TICKS)
    ap.add_argument("--velocities", type=int, nargs="+", default=list(VELOCITIES))
    args = ap.parse_args(argv)
    result = run_all(args)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    print(f"wrote {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
