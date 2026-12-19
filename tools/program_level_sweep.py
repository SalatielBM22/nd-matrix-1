"""Organ, piano and whole-program levels of one program for the program's own layer levels and for
the levels a plugin host writes back (A:11 organ balance, `docs/research/a11-organ-balance.md`).

    uv run --with numpy python tools/program_level_sweep.py --ns4 NS4.exe --program P.ns4p \
        --work WORK --json out.json

When a plugin host moves any level parameter, `Stage4Params::sync_to_engine` writes the whole Levels
group from the host again (`crates/nord-plugin/src/program_hold/`), so the program levels are
replaced by `organ_a_level 0.8, piano_a_level 0.85, piano_b_level 0, synth_a_level 0.75, others 0`,
each times `master_level 0.8` (VERIFIED: `params.rs` defaults, `core_sync.rs::sync_levels`).
Sections are isolated through `global.section_enable_i` (organ 4, piano 2, synth 1). Levels are the
held-window RMS of `organ_level_census.held_rms_db` (EMPIRICAL measurement script).
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

from organ_level_census import held_rms_db

MASTER = 0.8
#: Host defaults of the layer levels (`crates/nord-plugin/src/params.rs`), times `MASTER`.
HOST_LEVELS = {
    "organ.layer_a_level": 0.8 * MASTER,
    "organ.layer_b_level": 0.0,
    "piano.layer_a.level": 0.85 * MASTER,
    "piano.layer_b.level": 0.0,
    "synth.layer_a.level": 0.75 * MASTER,
    "synth.layer_b.level": 0.0,
    "synth.layer_c.level": 0.0,
}
SECTIONS = {"organ": 4, "piano": 2, "synth": 1}
NOTE_SETS = {"note60": "60", "chord": "48,60,64,67,72"}
VELOCITIES = (20, 40, 64, 80, 100, 127)


def set_path(doc: dict, path: str, value: object) -> None:
    """Sets the dotted `path` of a nested dict; the key must exist."""
    *parents, last = path.split(".")
    node = doc
    for p in parents:
        node = node[p]
    if last not in node:
        raise KeyError(path)
    node[last] = value


def edited(doc: dict, levels: dict | None, sections: int | None) -> dict:
    """A deep copy of `doc` with the level set and the scene I sections applied."""
    out = json.loads(json.dumps(doc))
    for path, value in (levels or {}).items():
        set_path(out, path, value)
    if sections is not None:
        set_path(out, "global.section_enable_i", sections)
    return out


def balance(organ: float | None, piano: float | None) -> float | None:
    """Organ minus piano in dB; None when either is silent."""
    return None if organ is None or piano is None else organ - piano


def render(
    ns4: Path, prog: Path, wav: Path, notes: str, vel: int, flags: list[str]
) -> float | None:
    cmd = [str(ns4), "render-patch", str(prog), "--notes", notes, "--velocity", str(vel)]
    cmd += ["--frames", "24000", "--hold", "12000", *flags, "--wav", str(wav)]
    subprocess.run(cmd, check=True, capture_output=True)
    return held_rms_db(wav.read_bytes())


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ns4", type=Path, required=True)
    ap.add_argument("--program", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--json", type=Path, required=True)
    args = ap.parse_args(argv)
    args.work.mkdir(parents=True, exist_ok=True)
    js = args.work / "p.json"
    subprocess.run(
        [str(args.ns4), "convert", str(args.program), "--to-json", str(js)],
        check=True,
        capture_output=True,
    )
    doc = json.loads(js.read_text(encoding="utf-8"))
    rows = []
    for lname, levels in (("program", None), ("host", HOST_LEVELS)):
        progs = {}
        for sname, bits in (*SECTIONS.items(), ("all", None)):
            pj, pn = args.work / f"{lname}_{sname}.json", args.work / f"{lname}_{sname}.ns4p"
            pj.write_text(json.dumps(edited(doc, levels, bits)), encoding="utf-8")
            subprocess.run(
                [str(args.ns4), "convert", str(pj), "--to-ns4p", str(pn)],
                check=True,
                capture_output=True,
            )
            progs[sname] = pn
        for nname, notes in NOTE_SETS.items():
            for vel in VELOCITIES:
                for oname, oflags in (("default", []), ("chain", ["--organ-level", "chain"])):
                    lv = {
                        s: render(args.ns4, progs[s], args.work / "t.wav", notes, vel, oflags)
                        for s in ("organ", "piano", "synth", "all")
                    }
                    rows.append(
                        {
                            "levels": lname,
                            "notes": nname,
                            "velocity": vel,
                            "organ_level": oname,
                            **lv,
                            "organ_minus_piano": balance(lv["organ"], lv["piano"]),
                        }
                    )
                    print(json.dumps(rows[-1]), flush=True)
    args.json.write_text(json.dumps(rows, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
