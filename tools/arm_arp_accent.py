#!/usr/bin/env python3
"""What the ARM adds to the key byte of an accented arpeggiator step.

Boots the firmware with an accented factory program in the Store record (the setup of
`arm_arp_events.py`), holds one key at each given velocity and reads the key words the ARM sends
the DSP (byte 1 = `0x80 + g`, `synth/key_velocity.rs`) after every note-on event of the arp player.
The CSV has one row per note-on: velocity, event index, accent flag and the `g` values sent.

    uv run --with unicorn python tools/arm_arp_accent.py CODE SRAM --eeprom target/oled/eeprom.bin \
        --program ".reference/progs/Rudiments.ns4p" --out docs/research/data/arp-accent.csv \
        20 70 100 127

Only numbers are written. About 4 minutes per velocity.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ACCENT_G = 0x38  # VERIFIED: `moveq r2, #0x38` of the listener `0xC0123A18` (pc 0xC0123AEC)
# VERIFIED (run): key words of voice slot n are `DM(0xC1DCC + 2 n)` and the next word
KEY_WORDS = range(0xC1DCC, 0xC1DF0)
RELEASE_FLAG = 0x4000_0000  # set on the word of a released voice
HEADER = "velocity,event,accent,g"


def expected_g(plain: int, accented: bool) -> int:
    """`g` of a step: the plain `g`, plus `ACCENT_G` saturating at 127 when accented."""
    return min(plain + ACCENT_G, 127) if accented else plain


def key_g(word: int) -> int | None:
    """`g` of a key-down word, `None` for a release word or a byte without bit 7."""
    byte = (word >> 8) & 0xFF
    if word & RELEASE_FLAG or byte < 0x80:
        return None
    return byte - 0x80


def rows(velocity: int, log: list[tuple]) -> list[tuple[int, int, int, str]]:
    """Rows from a log of `("on", index, accent)`, `("off", 0, 0)` and `("msg", dm_word, value)`
    entries. Words after an `off` event belong to the release and are dropped. A note-on without a
    key word (the second listener of the same step) gives no row.
    """
    out: list[tuple[int, int, int, str]] = []
    current: tuple[int, int] | None = None
    seen: set[int] = set()

    def flush() -> None:
        if current and seen:
            text = " ".join(str(g) for g in sorted(seen))
            out.append((velocity, current[0], current[1], text))

    for kind, a, b in log:
        if kind == "msg":
            g = key_g(b) if a in KEY_WORDS else None
            if current and g is not None:
                seen.add(g)
            continue
        flush()
        current, seen = ((a, b) if kind == "on" else None), set()
    flush()
    return out


def run(ns) -> list[tuple[int, int, int, str]]:  # noqa: ANN001  # pragma: no cover - needs firmware
    import arm_arp_events as events
    import arm_dsp_capture as dc
    import arm_keydown as kd
    import arm_program_load as apl
    import arm_screens as sc
    import arm_steady as ast
    import arm_sy_voice as sv
    import arm_voice_gate as vg

    session = sc.Session(ns.image, ns.sram)
    session.load_eeproms(
        apl.build_image(ns.eeprom.read_bytes(), ns.program.read_bytes(), ns.program.stem[:23])
    )
    kd.install_board_present(session.emu)
    session.boot()
    emu = session.emu
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    emu.install_dsp_ports()
    dc.install_dsp_ack(emu)
    vg.install_spi_neutral(emu)
    rec = events.Recorder(emu, ns.tempo)
    dc.run_phase(rig, dc.LOAD_TICKS, "load")
    dc.run_phase(rig, dc.IDLE_TICKS, "idle")
    session.load_state(session.state_bytes())
    log: list[tuple] = []

    def on_event(_uc, _a, _s, _u) -> None:  # noqa: ANN001
        ev = emu.reg(1)
        if emu.read32(ev) == 0:  # note on: `[ev+4]` index, `[ev+0x14]` accent
            log.append(("on", emu.read32(ev + 4), emu.read32(ev + 0x14)))
        else:  # note off, or the retrigger pseudo event
            log.append(("off", 0, 0))

    emu.uc.hook_add(emu._u.UC_HOOK_CODE, on_event, begin=events.LISTENER, end=events.LISTENER)
    out: list[tuple[int, int, int, str]] = []
    for velocity in ns.velocities:
        session.reset()
        log.clear()
        rec.restart_masters()
        ast.run_ticking(emu, events.INSNS_PER_TICK * 3, per_tick=events.INSNS_PER_TICK)
        emu.clear_messages()
        rig.send(kd.note_on(ns.key, velocity))
        for _ in range(int(ns.seconds * events.TICK_HZ)):
            ast.run_ticking(emu, events.INSNS_PER_TICK, per_tick=events.INSNS_PER_TICK)
            sv.pump(emu)
            log.extend(("msg", m.dm_word, m.word2) for m in emu.messages)
            emu.clear_messages()
        out.extend(rows(velocity, log))
        print(f"velocity {velocity}: {len(out)} rows", flush=True)
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the local firmware
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--eeprom", type=Path, required=True)
    ap.add_argument("--program", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--key", type=int, default=60)
    ap.add_argument("--tempo", type=float, default=120.0, help="Master Clock BPM fed to the sync")
    ap.add_argument("--seconds", type=float, default=1.1)
    ap.add_argument("velocities", type=int, nargs="+")
    ns = ap.parse_args(argv)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    lines = [HEADER] + [",".join(str(v) for v in row) for row in run(ns)]
    ns.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
