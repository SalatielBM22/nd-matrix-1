#!/usr/bin/env python3
"""Per-core ARM message scripts (loaded pass, key held) for the LLE benchmark and engine.

`lle_sharc_bench --core NAME=IMAGE,PRESET,SCRIPT` and `nord_sharc::runner::msg::parse_msg_text`
take `PASS W1 W2` lines (W1 = DM word, `--msg-base 0`). `arm_org_stream.py` writes them for one
phase and one core at a time and drops the boot traffic; this tool runs the real ARM firmware once
and writes, for **every** DSP core that has a message path (PNO 1 and 2, ORG 1 and 2, FX 1 and 2,
SY1SY2, SMP), one script of the whole history up to "program loaded, key held":

    boot   the boot's DSP messages (`arm_bulk_tables.py capture` -> `boot_log.jsonl`, phase `boot`,
           80,815 messages that the harness of `arm_org_stream.py` never sees; optional)
    load   800 ticks after the boot: the program recall and the initial push
    idle   300 ticks with nothing pressed
    key1   one note-on (C4, velocity 100) and 40 ticks with the key held

Files per core in `--out` (derived from firmware traffic: git-ignored, never committed, D20/D128):

    <stem>.script        natural pass numbers (`floor(tick * 21.70)`, boot at pass 0)
    <stem>.flat.script   every message at pass 0 in send order (what `lle_sharc_bench` reads)
    manifest.json        messages per core and phase, FNV-1a 64 of each flat script, no words

The cores that run under the `org` / `org1` presets read `DM(0x3E021)` (external-port DMA register
block, `org-system-run.md` s1); the flat script of those cores starts with the stub
`0 0x3e021 1` (ASSUMED value, the same stub as the `--pre 0x3e021=1` of the earlier runs).

    C=target/fw_unpacked
    uv run --with unicorn --with capstone python tools/arm_bulk_tables.py capture \
        $C/bank0_CODE.bin $C/bank0_SRAM.bin --out target/bulk
    uv run --with unicorn --with capstone python tools/lle_core_scripts.py capture \
        $C/bank0_CODE.bin $C/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
        "factory_programs/Program/Bank A/B3 Chords n Solo.ns4p" \
        --boot-log target/bulk/boot_log.jsonl --out .reference/scripts

Evidence and limits: `docs/research/sharc-lle-realtime.md` (section "Message scripts for every
core"). A run takes about 5 minutes of CPU.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

import arm_bulk_tables as bt
import arm_emu as ae
import arm_org_stream as aos

# Every DSP core that receives ARM messages: (chip, core, file stem, `lle_sharc_bench` preset).
# Path 1 chips (SY, SMP) have one core, numbered 0 by `arm_emu.Message.core`.
CORES = (
    ("PNO", 1, "pno1", "pno"),
    ("PNO", 2, "pno2", "org"),
    ("ORG", 1, "org1", "org1"),
    ("ORG", 2, "org2", "org"),
    ("FX", 1, "fx1", "fx1"),
    ("FX", 2, "fx2", "fx2"),
    ("SY", 0, "sy", "sy"),
    ("SMP", 0, "smp", "smp"),
)
# Presets whose image reads `DM(0x3E021)` in pass 15 (`org-system-run.md` s1) and the stub line.
STUB_PRESETS = ("org", "org1")
STUB = (0x3E021, 1)
# Phases in time order, with their length in ARM ticks (`arm_org_stream` constants); `boot` has no
# ticks, its messages go before everything at pass 0.
PHASES = (
    ("boot", 0),
    ("load", aos.LOAD_TICKS),
    ("idle", aos.IDLE_TICKS),
    ("key1", aos.KEY_TICKS),
)


@dataclass(frozen=True)
class Entry:
    """One message with the phase it came from and its pass number."""

    pass_: int
    phase: str
    tick: int
    message: ae.Message


def boot_messages(jsonl: str) -> list[tuple[int, ae.Message]]:
    """`(0, Message)` rows of the `boot` phase of an `arm_bulk_tables.py capture` log.

    The `settle N` phases are the capture harness's own post-boot traffic and are skipped: the
    `load` phase of this tool replaces them. Lines that are not a message object are skipped.
    """
    rows = []
    for line in jsonl.splitlines():
        try:
            d = json.loads(line)
            if d.get("phase") != "boot":
                continue
            rows.append(
                (
                    0,
                    ae.Message(
                        path=int(d["path"]),
                        comm=int(d["comm"]),
                        word1=int(str(d["w1"]), 0),
                        word2=int(str(d["w2"]), 0),
                        pc=int(str(d.get("pc", 0)), 0),
                    ),
                )
            )
        except (ValueError, KeyError, TypeError):
            continue
    return rows


def timeline(phases: dict[str, list[tuple[int, ae.Message]]]) -> list[Entry]:
    """All messages of the phases in time order with absolute pass numbers.

    A message of tick `t` of a phase that starts at tick `s` reaches the DSP at pass
    `floor((s + t) * 21.70)` (`arm_org_stream.tick_to_pass`, ASSUMED mapping); the `boot` phase
    is at pass 0. Phases missing from `phases` are skipped but still take their ticks.
    """
    out: list[Entry] = []
    start = 0
    for name, ticks in PHASES:
        for t, m in phases.get(name, []):
            at = 0 if name == "boot" else aos.tick_to_pass(start + t)
            out.append(Entry(at, name, start + t, m))
        start += ticks
    return out


# Data words in one core window (`nord_lle::route::DM_WORDS`): a path 2 store above it is dropped.
DM_WORDS = 0x10_0000


def route(m: ae.Message) -> tuple[str, int, int] | None:
    """`(chip, core, DM word)` a message is delivered to, or `None` when no core takes it.

    The same rules as `nord_lle::route::classify`: path 2 of FX, PNO and ORG addresses core 1 or 2
    by its byte address; a store to the L2 window (`0x20000000..0x28000000`, wavetables) goes to
    core 2 of the chip as data word `byte >> 2`; path 1 (SY, SMP) is a DM word of core 0.
    """
    if m.path == 1 and m.comm in (3, 4):
        return m.chip, 0, m.word1
    if m.path != 2 or m.comm not in (0, 1, 2):
        return None
    if bt.is_l2_word(m):
        return m.chip, 2, m.word1 >> 2
    if not bt.is_dsp_word(m) or m.dm_word >= DM_WORDS:
        return None
    return m.chip, m.core, m.dm_word


def reaches(m: ae.Message, chip: str, core: int) -> bool:
    """True when `m` is delivered to `core` of `chip`."""
    target = route(m)
    return target is not None and target[:2] == (chip, core)


def core_entries(entries: list[Entry], chip: str, core: int) -> list[Entry]:
    return [e for e in entries if reaches(e.message, chip, core)]


def render(entries: list[Entry], flat: bool, stub: bool = False) -> str:
    """`PASS W1 W2  # phase tick pc` lines; `flat` puts every message at pass 0."""
    lines = []
    if stub:
        lines.append(f"0 {STUB[0]:#x} {STUB[1]:#x}  # STUB (ASSUMED): external-port DMA register")
    for e in entries:
        m = e.message
        at = 0 if flat else e.pass_
        word = (route(m) or (m.chip, 0, m.dm_word))[2]
        lines.append(f"{at} {word:#x} {m.word2:#010x}  # {e.phase} tick {e.tick} pc {m.pc:#x}")
    return "\n".join(lines) + ("\n" if lines else "")


def digest(text: str) -> str:
    """FNV-1a 64 of `text` (the project's fingerprint; a hash, never the words)."""
    h = 0xCBF29CE484222325
    for b in text.encode():
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def scripts(entries: list[Entry]) -> tuple[dict[str, str], dict[str, object]]:
    """`({file name: text}, manifest)` for every core of [`CORES`] that has a message."""
    files: dict[str, str] = {}
    manifest: dict[str, object] = {}
    for chip, core, stem, preset in CORES:
        mine = core_entries(entries, chip, core)
        if not mine:
            continue
        stub = preset in STUB_PRESETS
        flat = render(mine, flat=True, stub=stub)
        files[f"{stem}.script"] = render(mine, flat=False, stub=stub)
        files[f"{stem}.flat.script"] = flat
        manifest[stem] = {
            "chip": chip,
            "core": core,
            "preset": preset,
            "messages": len(mine) + int(stub),
            "by_phase": dict(Counter(e.phase for e in mine)),
            "last_pass": max(e.pass_ for e in mine),
            "flat_fnv1a64": digest(flat),
        }
    return files, manifest


def write_scripts(entries: list[Entry], out: Path) -> dict[str, object]:
    files, manifest = scripts(entries)
    out.mkdir(parents=True, exist_ok=True)
    for name, text in files.items():
        (out / name).write_text(text, "utf-8")
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1, sort_keys=True), "utf-8")
    return manifest


def capture(
    code: Path, sram: Path, eeprom: Path, program: Path, boot_log: Path | None
) -> list[Entry]:  # pragma: no cover - needs the firmware
    """Runs the ARM firmware (`arm_org_stream.capture`) and merges the boot log."""
    phases = {name: rows for name, (rows, _s) in aos.capture(code, sram, eeprom, program).items()}
    if boot_log is not None:
        phases["boot"] = boot_messages(boot_log.read_text("utf-8"))
    return timeline(phases)


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    cap = sub.add_parser("capture", help="run the ARM firmware and write the scripts")
    cap.add_argument("image", type=Path)
    cap.add_argument("sram", type=Path)
    cap.add_argument("--eeprom", type=Path, required=True)
    cap.add_argument("program", type=Path)
    cap.add_argument("--boot-log", type=Path, default=None)
    cap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    entries = capture(ns.image, ns.sram, ns.eeprom, ns.program, ns.boot_log)
    print(json.dumps(write_scripts(entries, ns.out), indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
