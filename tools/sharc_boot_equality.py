#!/usr/bin/env python3
"""Boot-state equality of the SY and SMP chips: what the ARM sends against what the DSP holds.

Replays the ARM boot messages of one chip (`arm_bulk_tables.py capture`, `boot_log.jsonl`) into
its image under `sharc-live` (the messages go through the chip's own FIFO interrupt), runs
passes, and reads every data word the ARM wrote back. A word that differs is watched in a second
run: `consumed` means the DSP stored the sent value and then replaced it (a command mailbox).

    python tools/ns4_dsp_raw.py DIR/dsp_image_3_SY1SY2.bin --sram sy.bin \
        --other DIR/dsp_image_4_SMP.bin
    cargo build --release -p nord-sharc --bin sharc-live
    python tools/sharc_boot_equality.py SY sy.bin --passes 2000
    python tools/sharc_boot_equality.py SMP smp.bin --passes 3000

The log, the images and the words stay local (D128). Research: `docs/research/arm-boot-state.md`.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from collections.abc import Callable, Iterable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Protocol

CHIPS = ("SY", "SMP")
# Addresses from here on are the external bus of the chip (flash and SPI ports), not data words.
EXTERNAL_BASE = 0x0100_0000


class Chip(Protocol):
    def send(self, command: str) -> None: ...

    def ask(self, command: str) -> str: ...

    def close(self) -> None: ...


@dataclass
class Result:
    messages: int
    words: int
    # address -> True when the DSP stored the sent value and replaced it itself
    different: dict[int, bool] = field(default_factory=dict)

    @property
    def identical(self) -> int:
        return self.words - len(self.different)

    @property
    def equal(self) -> bool:
        return all(self.different.values())


class LiveChip:
    """`sharc-live` over its line protocol."""

    def __init__(self, exe: Path, image: Path, chip: str) -> None:  # pragma: no cover - needs DSP
        self.proc = subprocess.Popen(
            [str(exe), str(image), f"--{chip.lower()}", "--fifo-pace", "0"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        ready = self.proc.stdout.readline().strip()
        if ready != "READY":
            raise RuntimeError(f"sharc-live did not boot the image: {ready!r}")

    def send(self, command: str) -> None:  # pragma: no cover - needs DSP
        self.proc.stdin.write(command + "\n")

    def ask(self, command: str) -> str:  # pragma: no cover - needs DSP
        self.send(command)
        self.proc.stdin.flush()
        return self.proc.stdout.readline().strip()

    def close(self) -> None:  # pragma: no cover - needs DSP
        self.proc.communicate("Q\n")


def chip_messages(lines: Iterable[str], chip: str) -> list[tuple[int, int]]:
    """`(address, value)` of every boot and settle message of `chip`, in send order."""
    records = (json.loads(line) for line in lines if line.strip())
    return [(int(r["w1"], 16), int(r["w2"], 16)) for r in records if r["chip"] == chip]


def expected_words(messages: list[tuple[int, int]]) -> dict[int, int]:
    """Last value the ARM sent to every data word."""
    return {a: v for a, v in messages if a < EXTERNAL_BASE}


def replay(chip: Chip, messages: list[tuple[int, int]], passes: int) -> None:
    """Deliver every message and run `passes`; the FIFO must be empty afterwards."""
    for address, value in messages:
        chip.send(f"M {address:#x} {value:#x}")
    reply = chip.ask(f"P {passes}")
    if "halted=0" not in reply or "queued:0," not in reply:
        raise RuntimeError(f"the chip did not take every message: {reply}")


def read_word(chip: Chip, address: int) -> int:
    reply = chip.ask(f"D {address:#x} 1").split()
    if len(reply) != 3 or reply[0] != "D":
        raise RuntimeError(f"bad read of {address:#x}: {reply}")
    return int(reply[2], 16)


def stored_then_replaced(hits: str, sent: int) -> bool:
    """`W pc:addr:value ...`: the sent value was written and a later write changed it."""
    values = [int(item.split(":")[2], 16) for item in hits.split()[1:]]
    return sent in values and values[-1] != sent


def check(spawn: Callable[[], Chip], messages: list[tuple[int, int]], passes: int) -> Result:
    """Replay, read every word back, then watch each word that differs."""
    want = expected_words(messages)
    chip = spawn()
    try:
        replay(chip, messages, passes)
        different = [a for a, v in sorted(want.items()) if read_word(chip, a) != v]
    finally:
        chip.close()
    result = Result(messages=len(messages), words=len(want))
    for address in different:
        chip = spawn()
        try:
            chip.ask(f"W {address:#x} 1")
            replay(chip, messages, passes)
            result.different[address] = stored_then_replaced(chip.ask("W"), want[address])
        finally:
            chip.close()
    return result


def report(name: str, result: Result) -> str:
    lines = [
        f"{name}: {result.messages} messages, {result.words} data words, "
        f"{result.identical} identical"
    ]
    for address, consumed in sorted(result.different.items()):
        how = "consumed by the DSP (mailbox)" if consumed else "DIFFERENT"
        lines.append(f"  {address:#x}: {how}")
    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("chip", choices=CHIPS)
    p.add_argument("image", type=Path, help="flat image from ns4_dsp_raw.py --sram")
    p.add_argument("--log", type=Path, default=Path("target/bulk/boot_log.jsonl"))
    p.add_argument("--live", type=Path, default=Path("target/release/sharc-live"))
    p.add_argument("--passes", type=int, default=3000)
    return p


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    args = build_parser().parse_args(argv)
    with args.log.open() as log:
        messages = chip_messages(log, args.chip)
    result = check(lambda: LiveChip(args.live, args.image, args.chip), messages, args.passes)
    print(report(args.chip, result))
    return 0 if result.equal else 1


if __name__ == "__main__":
    sys.exit(main())
