#!/usr/bin/env python3
"""Per-program cause table for the programs the LLE census leaves silent (derived numbers only).

`lle_program_census.py` renders every factory program through the LLE and marks 351 of 535 rows
`lle_silent`. A silent row says nothing about WHY. This tool reads the census CSV, the decoded
program (`ns4 inspect --json`, scene I layers at key 60 through `program_expect.expect`) and an
optional `--synth-tap` probe (`lle_engine_run`, one peak per program) and writes one row per
program: its layer kinds, the lanes the LLE has no audible path for, and the first missing gate.

    python tools/lle_silent_causes.py classify --census docs/research/data/lle-program-census.csv \
        --programs C:/tmp/census/progs --probe C:/tmp/census/probe.csv \
        --out docs/research/data/lle-silent-causes.csv --ns4 target/release/ns4

    python tools/lle_silent_causes.py probe --census CENSUS.csv --work C:/tmp/census \
        --programs C:/tmp/census/progs --ns4 target/release/ns4 \
        --lle-engine-run target/release/lle_engine_run --out C:/tmp/census/probe.csv --jobs 12
    # arpeggiator programs that stay silent: again with the Master Clock feed
    ... probe ... --master-clock --retest C:/tmp/census/probe.csv --out C:/tmp/census/probe_mc.csv

Provenance: EMPIRICAL (one deterministic run per program); the lane to cause mapping is the
reading of `docs/research/lle-parity-census.md` s5 and `lle-silent-programs.md`, not a proof.
No firmware bytes, programs or audio are committed (D20, D128).
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import subprocess
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import program_expect as pe

#: Lanes of the LLE that a layer needs, and the gate each one is missing today.
LANES = {
    "synth": (
        "observed: the synth key handler sends no key word `DM(0xC1DCC + slot)` for the analog "
        "layer and the voice channels stay zero, with `--synth-tap` and `--master-clock`; the "
        "cause inside the handler is open (OQ83); its sample layer A plays in `sy-key`"
    ),
    "synth_tap": (
        "audible only with an opt-in synth tap "
        "(`--synth-tap` in `lle_engine_run`, `NS4_LLE_SYNTH_TAP` in `lle_golden`, D390)"
    ),
    "sample": "SY sample lane silent even in `sy-key` (stand-in sample bound to every layer)",
    "sample_bc": "SY words 2 to 5 (layers B and C) are not routed to FX1 (ns4-jejc)",
    "piano": "SMP lane: needs `smp-key`, the SMP bus tap and the program's own `.npno` (ns4-d83b)",
    "organ": "organ lane did not sound at pno1 for this program",
}
#: Order of the primary cause when several lanes are missing (largest reach first).
PRIORITY = ("synth", "synth_tap", "sample", "sample_bc", "piano", "organ")
#: Cause of a silent plain row with no missing lane: another scenario already plays it.
SCENARIO_GATE = "plain `pno-key` is the wrong scenario: `sy-key` plays it with a stand-in sample"
FIELDS = (
    "entry", "name", "layers", "key_sounding", "arp", "plain", "route", "sy", "probe_peak",
    "probe_mc_peak", "missing", "primary", "gate", "smp", "after",
)  # fmt: skip
#: Peak of the host buffer (full scale 1.0) above which a probe counts as audible.
AUDIBLE_PEAK = 1e-6


def name_of(entry: str) -> str:
    """Program name of a backup entry (`Program/Bank A/Name.ns4p`)."""
    return Path(entry).stem


def slug(entry: str) -> str:
    """Directory-safe id of a backup entry, as `lle_program_census.slug`."""
    p = Path(entry)
    return re.sub(r"[^A-Za-z0-9]+", "_", f"{p.parent.name}__{p.stem}").strip("_")


def layer_kinds(d: dict, exp: dict) -> list[dict]:
    """Scene I layers with gain and level above 0 at the key: `{name, kind}`.

    Kind: organ model, `piano`, or the synth oscillator mode (`Sample` is the SAMPLE engine).
    """
    out = []
    for name, info in exp["layers"].items():
        if not (info["gain"] > 0 and info["level"] > 0):
            continue
        if name.startswith("organ"):
            kind = d["organ"]["model_b" if name.endswith("b") else "model"]
        elif name.startswith("piano"):
            kind = "piano"
        else:
            kind = d["synth"]["layer_" + name[-1]]["osc_mode"]
        out.append({"name": name, "kind": str(kind)})
    return out


def lanes_missing(layers: list[dict], status: dict, probe: float | None) -> list[str]:
    """Lanes with a sounding layer for which the LLE has no audible path in this census.

    `status` holds the census status of `plain`, `route`, `sy` (absent when not run). A synth
    layer counts as served when the `--synth-tap` probe peaks; a sample layer when `sy-key`
    compared and layer A is a sample (B and C stay unrouted, `sy_slot_census`).
    """
    names = {lay["name"] for lay in layers}
    samples = {lay["name"] for lay in layers if lay["kind"] == "Sample"}
    missing = []
    if any(n.startswith("synth") and n not in samples for n in names):
        missing.append("synth_tap" if probe is not None and probe > AUDIBLE_PEAK else "synth")
    if samples:
        if status.get("sy") != "compared":
            missing.append("sample")
        elif "synth_a" not in samples or samples - {"synth_a"}:
            missing.append("sample_bc")
    if any(n.startswith("piano") for n in names):
        missing.append("piano")
    if any(n.startswith("organ") for n in names) and status.get("plain") != "compared":
        missing.append("organ")
    return missing


def primary_of(missing: list[str]) -> str:
    """First of `PRIORITY` among the missing lanes, else `audible`."""
    for lane in PRIORITY:
        if lane in missing:
            return lane
    return "audible"


def classify_row(
    entry: str,
    d: dict,
    status: dict,
    probe: float | None,
    probe_mc: float | None = None,
    key: int = 60,
) -> dict:
    """One output row of the cause table for a decoded program and its census statuses."""
    exp = pe.expect(d, key)
    layers = layer_kinds(d, exp)
    if not layers:
        missing, primary, gate = [], "key_silent", "no scene I layer has gain and level at the key"
    else:
        served = max(x for x in (probe, probe_mc, 0.0) if x is not None)
        missing = lanes_missing(layers, status, served)
        primary = primary_of(missing)
        gate = LANES.get(primary, "")
        if primary == "audible" and status.get("plain") != "compared":
            primary, gate = "scenario", SCENARIO_GATE
    return {
        "entry": entry,
        "name": name_of(entry),
        "layers": ";".join(f"{lay['name']}:{lay['kind']}" for lay in layers),
        "key_sounding": int(bool(layers)),
        "arp": int(exp["arp"]),
        "plain": status.get("plain", ""),
        "route": status.get("route", ""),
        "sy": status.get("sy", ""),
        "probe_peak": "" if probe is None else f"{probe:.6g}",
        "probe_mc_peak": "" if probe_mc is None else f"{probe_mc:.6g}",
        "missing": "+".join(missing),
        "primary": primary,
        "gate": gate,
    }


#: `after` value of a silent program that the opt-in `smp` census config (`lle_smp_census.py`)
#: compares: `smp-key` for a piano, `sy-key` for a sample on layer A.
SMP_COMPARED = "compared_smp"


def read_smp(path: Path | None) -> dict[str, str]:
    """`{entry: status}` of the `smp` census config CSV (`lle-smp-census.csv`)."""
    if path is None or not path.exists():
        return {}
    with path.open(encoding="utf-8", newline="") as fh:
        return {r["entry"]: r["status"] for r in csv.DictReader(fh)}


def apply_smp(row: dict, smp: dict[str, str]) -> dict:
    """`row` plus `smp` (status of the opt-in config) and `after` (the primary cause left).

    Only the `piano` and `scenario` primaries are routed by that config; a program it compares
    leaves the silent set, every other row keeps its primary.
    """
    status = smp.get(row["entry"], "")
    done = row["primary"] in ("piano", "scenario") and status == "compared"
    return {
        **row,
        "gate": LANES.get(row["primary"], row.get("gate", "")),
        "smp": status,
        "after": SMP_COMPARED if done else row["primary"],
    }


def read_status(census_csv: Path) -> dict[str, dict]:
    """`{entry: {config: status}}` from the census CSV (one row per scenario and config)."""
    out: dict[str, dict] = {}
    with census_csv.open(encoding="utf-8", newline="") as fh:
        for r in csv.DictReader(fh):
            out.setdefault(r["entry"], {})[r["config"]] = r["status"]
    return out


def read_probe(path: Path | None) -> dict[str, float]:
    """`{entry: host peak}` of the `--synth-tap` probe CSV (`entry,peak`)."""
    if path is None or not path.exists():
        return {}
    with path.open(encoding="utf-8", newline="") as fh:
        return {r["entry"]: float(r["peak"]) for r in csv.DictReader(fh)}


def needs_probe(layers: list[dict]) -> bool:
    """Whether a program has a sounding synth layer that is not a SAMPLE layer."""
    return any(x["name"].startswith("synth") and x["kind"] != "Sample" for x in layers)


def silent(status: dict) -> bool:
    """Whether the program is silent in the plain config (the census definition)."""
    return status.get("plain") != "compared"


def summarize(rows: list[dict]) -> dict:
    """Counts of silent programs by primary cause and by lane (a program can miss several)."""
    sil = [r for r in rows if r["plain"] != "compared"]
    by_primary = Counter(r["primary"] for r in sil)
    by_lane = Counter(lane for r in sil for lane in r["missing"].split("+") if lane)
    return {"silent": len(sil), "primary": dict(by_primary), "lane": dict(by_lane)}


def summarize_after(rows: list[dict]) -> dict:
    """Silent programs by `after` cause (the silent set is the plain config's)."""
    sil = [r for r in rows if r["plain"] != "compared"]
    return {"silent": len(sil), "after": dict(Counter(r["after"] for r in sil))}


def cmd_update(a: argparse.Namespace) -> int:  # pragma: no cover - thin CLI
    if not a.smp.is_file():
        raise SystemExit(f"--smp {a.smp}: no such file, the cause table is left unchanged")
    smp = read_smp(a.smp)
    with a.causes.open(encoding="utf-8", newline="") as fh:
        rows = [apply_smp(r, smp) for r in csv.DictReader(fh)]
    tmp = a.out.with_name(a.out.name + ".tmp")
    write_csv(rows, tmp)
    tmp.replace(a.out)
    print(json.dumps(summarize_after(rows), indent=1))
    return 0


def write_csv(rows: list[dict], out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, FIELDS, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def peak_of_wav(path: Path) -> float:  # pragma: no cover - reads a local capture
    """Peak of a 32-bit float WAV written by `lle_engine_run --wav`."""
    import array
    import struct

    b = path.read_bytes()
    i = 12
    while i < len(b):
        tag, n = b[i : i + 4], struct.unpack("<I", b[i + 4 : i + 8])[0]
        if tag == b"data":
            a = array.array("f", b[i + 8 : i + 8 + n])
            return max((abs(x) for x in a), default=0.0)
        i += 8 + n
    return 0.0


def probe_one(args: argparse.Namespace, entry: str) -> tuple[str, float]:  # pragma: no cover
    """Runs `lle_engine_run --synth-tap` on the census world of `entry`; returns the host peak."""
    world = args.work / slug(entry)
    eeprom = world / "arm" / "eeprom.bin"
    if not eeprom.exists():
        eeprom.write_bytes((world / "arm" / "eeprom-organ.bin").read_bytes())
    wav = world / ("probe_mc.wav" if args.master_clock else "probe_synth_tap.wav")
    cmd = [
        str(args.lle_engine_run), "--dir", str(world), "--ticks", "12000", "--runs", "1",
        "--note-on", "1500:60:100", "--note-off", "7500:60", "--keep-boot-ports",
        "--volume", "127", "--synth-tap", "--wav", str(wav),
    ] + (["--master-clock"] if args.master_clock else [])  # fmt: skip
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return entry, peak_of_wav(wav)


def decode(ns4: Path, program: Path) -> dict:  # pragma: no cover - needs the local binary
    return pe.decode(ns4, program)


def cmd_classify(a: argparse.Namespace) -> int:  # pragma: no cover - thin CLI
    status, probes, probes_mc = read_status(a.census), read_probe(a.probe), read_probe(a.probe_mc)
    rows = []
    for entry in sorted(status):
        prog = a.programs / f"{slug(entry)}.ns4p"
        rows.append(
            classify_row(
                entry, decode(a.ns4, prog), status[entry], probes.get(entry), probes_mc.get(entry)
            )
        )
    write_csv(rows, a.out)
    print(json.dumps(summarize(rows), indent=1))
    return 0


def cmd_probe(a: argparse.Namespace) -> int:  # pragma: no cover - thin CLI
    status = read_status(a.census)
    todo = []
    retest = read_probe(a.retest)
    for e, s in sorted(status.items()):
        if a.retest is not None and retest.get(e, 1.0) > AUDIBLE_PEAK:
            continue
        if silent(s):
            d = decode(a.ns4, a.programs / f"{slug(e)}.ns4p")
            if needs_probe(layer_kinds(d, pe.expect(d, 60))):
                todo.append(e)
    print(f"probing {len(todo)} programs")
    with ThreadPoolExecutor(a.jobs) as pool:
        got = list(pool.map(lambda e: probe_one(a, e), todo))
    a.out.parent.mkdir(parents=True, exist_ok=True)
    with a.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.writer(fh, lineterminator="\n")
        w.writerow(("entry", "peak"))
        w.writerows((e, f"{p:.6g}") for e, p in got)
    return 0


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("classify")
    c.add_argument("--census", type=Path, required=True)
    c.add_argument("--programs", type=Path, required=True)
    c.add_argument("--probe", type=Path)
    c.add_argument("--probe-mc", type=Path, dest="probe_mc")
    c.add_argument("--out", type=Path, required=True)
    c.add_argument("--ns4", type=Path, required=True)
    c.set_defaults(fn=cmd_classify)
    u = sub.add_parser("update", help="add the smp-config columns to a cause table")
    u.add_argument("--causes", type=Path, required=True)
    u.add_argument("--smp", type=Path, required=True)
    u.add_argument("--out", type=Path, required=True)
    u.set_defaults(fn=cmd_update)
    p = sub.add_parser("probe")
    p.add_argument("--census", type=Path, required=True)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--programs", type=Path, required=True)
    p.add_argument("--ns4", type=Path, required=True)
    p.add_argument("--lle-engine-run", type=Path, required=True, dest="lle_engine_run")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=8)
    p.add_argument("--master-clock", action="store_true", dest="master_clock")
    p.add_argument("--retest", type=Path, help="probe CSV: only entries whose peak was silent")
    p.set_defaults(fn=cmd_probe)
    ns = ap.parse_args(argv)
    return ns.fn(ns)


if __name__ == "__main__":
    raise SystemExit(main())
