#!/usr/bin/env python3
"""The delay feedback effect `CHOR` of the booted firmware (`kDlyFbFxType` 6 and 7).

`words` compares, on one unit and every `kDlyFbkAmt` value, the context words the ARM writes for the
delay's chorus record with the words of Mod 2 `CHOR` (`kFx2Type` 4, 5) at the rate and amount of
`fx/fw_delay_chorus.rs`. `wiring` runs the delay record and the chorus record on the live oracle
and shows what the chorus processes.

    A="target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin"
    uv run --with unicorn python -I tools/fx_delay_chorus.py words $A --unit 0
    uv run --with unicorn python -I tools/fx_delay_chorus.py wiring $A

`--cache target/settled.snap` reuses the boot; `wiring` reads `--image` and `--sharc`.
Unit 0 is a synth unit, unit 4 a piano unit. Output is counts, addresses and levels only (D20).
"""

from __future__ import annotations

import argparse
import math
import subprocess
import sys
import tempfile
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# Delay type -> (Mod 2 type, `kFx2Rate`, `kFx2Amt` at feedback 0). VERIFIED by `words`.
VARIANTS = {6: (4, 32, 64), 7: (5, 85, 100)}
AMOUNT_AT_FULL = 32  # `kFx2Amt` at `kDlyFbkAmt` 127
ROUTINES = (0x123798, 0x1238EB)  # Mod 2 CHOR and its variation on FX core 1
# The context words of a chorus record, relative to its state pointer.
CONTEXT = range(-0x20, 0x40)
RECORD_STATE = 2  # word of the state pointer in a stage record
DLY_DRY = 0xC1D0A + 4  # delay context `c[4]` of the synth unit 0: the dry gain target
EDIT, ENABLE = 8_000_000, 40_000_000  # instruction windows of an edit and of an enable


def amount(delay_type: int, feedback: int) -> int:
    """`kFx2Amt` of the delay chorus at `kDlyFbkAmt` `feedback` (as `fw_delay_chorus::amount`)."""
    hi = VARIANTS[delay_type][2]
    return hi - math.ceil((hi - AMOUNT_AT_FULL) * feedback / 127)


def chorus_state(words: dict[int, int]) -> int | None:
    """State pointer of the chorus record among the written `{DM word: value}`."""
    for address, value in sorted(words.items()):
        if value in ROUTINES and address + RECORD_STATE in words:
            return words[address + RECORD_STATE]
    return None


def context(words: dict[int, int], state: int) -> dict[int, int]:
    """The written words of the context at `state`, keyed by offset."""
    return {a - state: w for a, w in words.items() if a - state in CONTEXT}


def differences(delay: dict[int, int], mod2: dict[int, int]) -> list[int]:
    """Offsets the delay wrote whose word differs from, or is missing in, the Mod 2 context."""
    return sorted(o for o, w in delay.items() if mod2.get(o) != w)


def bursts_end(levels: list[float], floor: float = 0.02) -> int:
    """Last frame above `floor` times the peak, plus one (0 for silence)."""
    peak = max(map(abs, levels), default=0.0)
    hot = [i for i, x in enumerate(levels) if abs(x) > floor * peak] if peak else []
    return hot[-1] + 1 if hot else 0


class Edits:  # pragma: no cover - needs the booted firmware
    """Effect edits of one unit, keeping every written word."""

    def __init__(self, rig, unit: int):
        self.rig = rig
        self.address, _ = rig.reset(unit, True)
        self.words: dict[int, int] = {}

    def set(self, name: str, value: int) -> None:
        window = ENABLE if name.endswith("Enable") else EDIT
        for m in self.rig.set(self.address, "Edt_Effects_" + name, value, window):
            self.words[m.dm_word] = m.word2


def delay_edits(rig, unit: int, delay_type: int) -> Edits:  # pragma: no cover - firmware
    e = Edits(rig, unit)
    e.set("kDlyFbFxType", delay_type)
    e.set("kDlyEnable", 1)
    return e


def mod2_edits(rig, unit: int, delay_type: int) -> Edits:  # pragma: no cover - firmware
    mod2_type, rate, _ = VARIANTS[delay_type]
    e = Edits(rig, unit)
    e.set("kFx2Type", mod2_type)
    e.set("kFx2Enable", 1)
    e.set("kFx2Rate", rate)
    return e


def words_report(rig, unit: int, values: list[int]) -> int:  # pragma: no cover - firmware
    failed = 0
    for delay_type in VARIANTS:
        # One rig: each capture resets the unit, so take the Mod 2 words first.
        mod2 = mod2_edits(rig, unit, delay_type)
        mod2_state = chorus_state(mod2.words)
        if mod2_state is None:  # the organ unit installs other routines
            print(f"unit {unit} type {delay_type}: no chorus record")
            failed += 1
            continue
        want: dict[int, dict[int, int]] = {}
        for v in sorted({amount(delay_type, fb) for fb in values}):
            mod2.set("kFx2Amt", v)
            want[v] = context(mod2.words, mod2_state)
        dly = delay_edits(rig, unit, delay_type)
        state = chorus_state(dly.words)
        if state is None:
            print(f"unit {unit} type {delay_type}: no chorus record")
            failed += 1
            continue
        total, bad = 0, 0
        for fb in values:
            dly.set("kDlyFbkAmt", fb)
            got = context(dly.words, state)
            total += len(got)
            bad += len(differences(got, want[amount(delay_type, fb)]))
        print(
            f"unit {unit} type {delay_type}: {total} words at {len(values)} feedback values, "
            f"{bad} differ from Mod 2 type {VARIANTS[delay_type][0]}"
        )
        failed += bad
    return failed


def wiring_report(rig, image: Path, sharc: Path) -> int:  # pragma: no cover - firmware
    """A 200 frame burst through both records: what the chorus adds to the delay output."""
    import fx_oracle_live as live
    import numpy as np

    lead = 3000
    frames = 8000
    sig = np.zeros((lead * 4 + frames, 2), np.float32)
    tone = 0.5 * np.sin(2 * np.pi * 1000 * np.arange(200) / live.FRAME_RATE)
    sig[lead * 4 : lead * 4 + 200] = tone[:, None]
    ends, peaks = {}, {}
    with tempfile.TemporaryDirectory() as tmp:
        live.write_wav(Path(tmp) / "in.wav", sig)
        for name, delay_type, extra in (
            ("off", 0, []),
            ("chor", 6, []),
            ("chor, delay dry gain 0", 6, [(DLY_DRY, live.f32(0.0))]),
        ):
            e = delay_edits(rig, 0, delay_type)
            e.set("kDlyMix", 64)
            words = live.null_chain() + [(live.MASTER, live.F_ONE)]
            words += sorted(e.words.items()) + extra
            script = Path(tmp) / "words.script"
            script.write_text("".join(f"0 0x{a:x} 0x{w:x}\n" for a, w in words))
            out = Path(tmp) / "out.wav"
            subprocess.run(
                [str(sharc), str(image), "--core", "1", "--passes", str(len(sig) // 4)]
                + ["--script", str(script), "--in-wav", str(Path(tmp) / "in.wav")]
                + ["--wav", str(out)],
                check=True,
                capture_output=True,
            )
            left = [float(x) for x in live.read_wav(out)[lead * 4 :, 0]]
            ends[name], peaks[name] = bursts_end(left), max(map(abs, left))
            print(f"{name}: output ends at frame {ends[name]}, peak {peaks[name]:.5f}")
    ok = ends["chor"] > ends["off"] and peaks["chor, delay dry gain 0"] == 0.0
    print("the chorus processes the delay output, dry included" if ok else "NOT as expected")
    return 0 if ok else 1


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("command", choices=("words", "wiring"))
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--params", type=Path, default=Path("docs/research/arm-edit-params.csv"))
    ap.add_argument("--unit", type=int, default=0)
    ap.add_argument("--step", type=int, default=1, help="step through kDlyFbkAmt 0..127")
    ap.add_argument("--image", type=Path, default=Path("target/sram/core1_sram.bin"))
    ap.add_argument("--sharc", type=Path, default=Path("target/release/sharc-fxlive"))
    ns = ap.parse_args(argv)
    import fx_enable

    rig = fx_enable.Rig(ns.code, ns.sram, ns.cache, ns.params)
    if ns.command == "wiring":
        return wiring_report(rig, ns.image, ns.sharc)
    values = sorted({*range(0, 128, ns.step), 127})
    return 1 if words_report(rig, ns.unit, values) else 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
