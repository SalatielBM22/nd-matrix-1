"""Boot-state equality of SY / SMP, with a fake chip in place of `sharc-live`."""

from __future__ import annotations

import json

import pytest
import sharc_boot_equality as eq


class FakeChip:
    """Stores every message at the next `P`; `mailbox` words are cleared by the "program",
    `lost` words are never stored."""

    def __init__(self, mailbox=(), lost=(), queued=0):
        self.memory: dict[int, int] = {}
        self.pending: list[tuple[int, int]] = []
        self.mailbox, self.lost, self.queued = set(mailbox), set(lost), queued
        self.watched: int | None = None
        self.hits: list[str] = []
        self.closed = False

    def send(self, command: str) -> None:
        kind, address, value = command.split()
        assert kind == "M"
        self.pending.append((int(address, 16), int(value, 16)))

    def _write(self, address: int, value: int) -> None:
        self.memory[address] = value
        if address == self.watched:
            self.hits.append(f"1c0000:{address:x}:{value:x}")

    def ask(self, command: str) -> str:
        head, *rest = command.split()
        if head == "P":
            for address, value in self.pending:
                if address not in self.lost:
                    self._write(address, value)
                if address in self.mailbox:
                    self._write(address, 0)
            return f"P req={rest[0]} halted=0 sy=isrs:2,queued:{self.queued},refills:0"
        if head == "D":
            address = int(rest[0], 16)
            return f"D {address:x} {self.memory.get(address, 0):x}"
        if head == "W" and rest:
            self.watched = int(rest[0], 16)
            return "W"
        return " ".join(["W", *self.hits])

    def close(self) -> None:
        self.closed = True


MESSAGES = [(0x92518, 1), (0x08000000, 0x8000), (0x93000, 5), (0x93000, 7), (0xB2031, 1)]


def test_messages_of_one_chip_keep_their_order():
    lines = [
        json.dumps({"chip": c, "w1": f"0x{a:08x}", "w2": f"0x{v:08x}"})
        for c, a, v in [("SY", 1, 2), ("SMP", 3, 4), ("SY", 1, 5)]
    ]
    assert eq.chip_messages([*lines, "\n"], "SY") == [(1, 2), (1, 5)]


def test_expected_words_take_the_last_value_and_skip_the_external_bus():
    assert eq.expected_words(MESSAGES) == {0x92518: 1, 0x93000: 7, 0xB2031: 1}


def test_an_equal_chip_and_a_consumed_mailbox():
    chips: list[FakeChip] = []

    def spawn():
        chips.append(FakeChip(mailbox={0xB2031}))
        return chips[-1]

    result = eq.check(spawn, MESSAGES, 10)
    assert (result.words, result.identical, result.different) == (3, 2, {0xB2031: True})
    assert result.equal
    assert len(chips) == 2 and all(c.closed for c in chips)
    assert "0xb2031: consumed by the DSP (mailbox)" in eq.report("SMP", result)


def test_a_word_that_never_lands_is_a_difference():
    result = eq.check(lambda: FakeChip(lost={0x92518}), MESSAGES, 10)
    assert result.different == {0x92518: False}
    assert not result.equal
    assert "0x92518: DIFFERENT" in eq.report("SY", result)


def test_messages_left_in_the_fifo_stop_the_check():
    with pytest.raises(RuntimeError, match="did not take every message"):
        eq.check(lambda: FakeChip(queued=3), MESSAGES, 10)


def test_a_bad_read_stops_the_check():
    class Broken(FakeChip):
        def ask(self, command):
            return "E bad" if command.startswith("D") else super().ask(command)

    with pytest.raises(RuntimeError, match="bad read"):
        eq.check(Broken, MESSAGES, 10)


def test_replaced_needs_the_sent_value_first():
    assert eq.stored_then_replaced("W 1:5:1 2:5:0", 1)
    assert not eq.stored_then_replaced("W 1:5:1", 1)
    assert not eq.stored_then_replaced("W 1:5:0", 1)
    assert not eq.stored_then_replaced("W", 1)


def test_the_parser_takes_only_the_sample_chips():
    assert eq.build_parser().parse_args(["SY", "sy.bin"]).passes == 3000
    with pytest.raises(SystemExit):
        eq.build_parser().parse_args(["PNO", "x.bin"])
