#!/usr/bin/env python3
"""The arpeggiator RANGE span for every stored raw value, from the ARM firmware.

One process per raw value: A:16 layer C is patched (RANGE = raw, direction Down), a chromatic
octave 60..71 is held, and the highest note the firmware plays is read. A chromatic chord fills
the pool with every semitone below the span, so `span = top - 60 + 1` (and at least one whole
chord, 12). Committed output is numbers only.

    python tools/arm_arp_range.py run target/fw_unpacked/bank0_CODE.bin \
        target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
        ".reference/progs/Horizon Whl.ns4p" --raw 47 --out /tmp/r47.json
    python tools/arm_arp_range.py collect DIR --csv docs/research/data/arp-range-span.csv

With `--morphed X` the patched raw value is followed by a Morph dispatch of the fraction `X`
(Q16.16) to layer C before the keys go down, to read how the firmware treats a morphed Range:

    python tools/arm_arp_range.py run ... ".reference/progs/Horizon Whl.ns4p" --raw 7 \
        --morphed 7.5 --keys 60,64,67 --seconds 2 --tempo 120 --out /tmp/m.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

LOWEST = 60
KEYS = tuple(range(LOWEST, LOWEST + 12))
CSV_HEADER = "raw,top_note,span_semitones,distinct_notes"
DOWN = 1
LAYER_C_STORE = "synth6"
PARAM_TABLE = Path(__file__).resolve().parents[1] / "docs/research/arm-edit-params.csv"


def q16(value: float) -> int:
    """A morphed value as the firmware dispatches it (Q16.16)."""
    if not 0 <= value <= 127:
        raise ValueError(f"Range is 0..127, got {value}")
    return round(value * 65536)


def dispatch_range(emu, value: float) -> None:  # noqa: ANN001  # pragma: no cover - ARM run
    import arm_edit_capture as aec
    import arm_morph_census as mc
    import arm_program_morph as am

    if not any(b <= aec.SCRATCH <= e for b, e, _ in emu.uc.mem_regions()):
        emu.uc.mem_map(aec.SCRATCH, 0x1000)
    ids = {name: eid for eid, name in am.id_names(PARAM_TABLE).items()}
    store = mc.all_stores(emu)[LAYER_C_STORE]
    aec.apply_value(emu, store, ids["Edt_Syn_kArpRange"], q16(value), window=2_000_000)


def predicted_pool(keys: list[int], raw: int) -> list[int]:
    """The law under test: `k = min(raw // 8, 12)`, `k // 4 + 1` whole octaves of the chord, then
    the lowest `k % 4` notes (at most one chord) of the next octave."""
    k = min(raw // 8, 12)
    chord = sorted(keys)
    pool = [n + 12 * o for o in range(k // 4 + 1) for n in chord]
    return pool + [n + 12 * (k // 4 + 1) for n in chord[: k % 4]]


def span_of(notes: list[int]) -> tuple[int, int, int]:
    """`(top, span, distinct)` of a Down walk recorded from its second note.

    The recording starts one step late (`arp-fw-vs-native.md` s4), so the top is the first note
    plus one; the walk must descend by one semitone, which the chromatic chord guarantees.
    """
    if len(notes) < 2:
        raise ValueError("fewer than two notes played")
    if any(a - b != 1 and a != LOWEST for a, b in zip(notes, notes[1:], strict=False)):
        raise ValueError(f"not a chromatic Down walk: {notes}")
    top = max(notes[0] + 1, *notes)
    return top, top - LOWEST + 1, len(set(notes))


def csv_lines(runs: list[dict]) -> list[str]:
    rows = []
    for run in sorted(runs, key=lambda r: r["raw"]):
        top, span, distinct = span_of(run["notes"])
        rows.append(f"{run['raw']},{top},{span},{distinct}")
    return [CSV_HEADER, *rows]


def run(ns) -> dict:  # noqa: ANN001  # pragma: no cover - needs the local firmware
    import arm_arp_events as ev
    import arm_arp_flag_trace as ft
    import arm_dsp_capture as dc
    import arm_keydown as kd
    import arm_program_load as apl
    import arm_screens as sc
    import arm_steady as ast
    import arm_sy_voice as sv
    import arm_voice_gate as vg

    raw = ft.apply_patches(
        ns.program.read_bytes(), [f"C.range={ns.raw}", f"C.direction={DOWN}", "C.pattern_on=0"]
    )
    session = sc.Session(ns.image, ns.sram)
    session.load_eeproms(apl.build_image(ns.eeprom.read_bytes(), raw, ns.program.stem[:23]))
    kd.install_board_present(session.emu)
    session.boot()
    emu = session.emu
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    emu.install_dsp_ports()
    dc.install_dsp_ack(emu)
    vg.install_spi_neutral(emu)
    rec = ev.Recorder(emu, ns.tempo)
    dc.run_phase(rig, dc.LOAD_TICKS, "load")
    dc.run_phase(rig, dc.IDLE_TICKS, "idle")
    session.load_state(session.state_bytes())
    session.reset()
    rec.events.clear()
    rec.voice.clear()
    rec.objects.clear()
    rec.restart_masters()
    ast.run_ticking(emu, ev.INSNS_PER_TICK * 3, per_tick=ev.INSNS_PER_TICK)
    if ns.morphed is not None:
        dispatch_range(emu, ns.morphed)
    for key in ns.keys:
        rig.send(kd.note_on(key, 100))
    for tick in range(int(ns.seconds * ev.TICK_HZ)):
        ast.run_ticking(emu, ev.INSNS_PER_TICK, per_tick=ev.INSNS_PER_TICK)
        sv.pump(emu)
        rec.snapshot(tick)
    notes = [n for snap in rec.voice for n in snap["notes"]]
    return {"raw": ns.raw, "morphed": ns.morphed, "keys": ns.keys, "seconds": ns.seconds,
            "notes": notes, "voices": [s["notes"] for s in rec.voice]}  # fmt: skip


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("image", type=Path)
    r.add_argument("sram", type=Path)
    r.add_argument("program", type=Path)
    r.add_argument("--eeprom", type=Path, required=True)
    r.add_argument("--raw", type=int, required=True)
    r.add_argument("--keys", type=lambda t: [int(k) for k in t.split(",")], default=list(KEYS))
    r.add_argument("--seconds", type=float, default=0.5)
    r.add_argument("--tempo", type=float, default=300.0)
    r.add_argument("--morphed", type=float, help="fraction to dispatch after the load")
    r.add_argument("--out", type=Path, required=True)
    c = sub.add_parser("collect")
    c.add_argument("dir", type=Path)
    c.add_argument("--csv", type=Path, required=True)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    if ns.cmd == "run":
        ns.out.write_text(json.dumps(run(ns)) + "\n", encoding="utf-8")
    else:
        runs = [json.loads(p.read_text(encoding="utf-8")) for p in ns.dir.glob("*.json")]
        ns.csv.write_text("\n".join(csv_lines(runs)) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
