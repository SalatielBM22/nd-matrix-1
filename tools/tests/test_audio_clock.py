import os
import struct
import sys

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import audio_clock as a  # noqa: E402


def isa(top: int, low: int = 0) -> bytes:
    """One 48-bit ISA word, least significant parcel first."""
    return ((top << 32) | low).to_bytes(6, "little")


def kernel(*words: bytes) -> bytes:
    """A kernel image: three NOPs, the given words, padding to 0x600 bytes."""
    body = isa(0) * 3 + b"".join(words)
    return body + bytes(a.KERNEL_BYTES - len(body))


def load() -> bytes:
    return isa(0x107E, a.PMCTL)


def store() -> bytes:
    return isa(0x117E, a.PMCTL)


def clr(mask: int) -> bytes:
    return isa(0x142E, mask)


def setb(mask: int) -> bytes:
    return isa(0x140E, mask)


def wait(count: int) -> bytes:
    """`DO (PC, 1) UNTIL LCE, LCNTR = count` followed by its NOP body."""
    return ((0x0C << 40) | (count << 24) | 1).to_bytes(6, "little") + isa(0)


def test_isa_word_reads_the_least_significant_parcel_first():
    img = bytes([0x01, 0x00, 0x02, 0x00, 0x03, 0x00])
    assert a.isa_word(img, 0) == 0x0003_0002_0001
    with pytest.raises(ValueError):
        a.isa_word(img, 1)


def test_pmctl_block_replays_writes_waits_and_the_final_multiplier():
    k = kernel(
        load(),
        clr(0xC0),
        setb(0x240),
        store(),
        wait(16),
        clr(0x200),
        setb(0x8100),
        store(),
        wait(4096),
        load(),
        clr(0x13F),
        setb(0x8012),
        store(),
        wait(16),
        isa(0x0F10, 0x92180),  # I0 = ...: the first foreign word ends the block
    )
    prog = a.pmctl_program(k)
    assert [w for w, _ in prog.writes] == [0x240, 0x8140, 0x8052]  # 0x13F keeps bit 6
    assert [t for _, t in prog.writes] == [16, 4096, 16]
    assert prog.final == 0x8052 and prog.pllm == 18
    assert prog.first_word == 3
    assert prog.touched == 0xC0 | 0x240 | 0x200 | 0x8100 | 0x13F | 0x8012


def test_pmctl_block_without_a_store_or_a_start_is_an_error():
    with pytest.raises(ValueError):
        a.pmctl_program(kernel(isa(0x0F10, 1)))
    with pytest.raises(ValueError):
        a.pmctl_program(kernel(load(), clr(1)))
    # a wait loop before any write has no write to belong to
    with pytest.raises(ValueError):
        a.pmctl_program(kernel(load(), wait(16), store()))
    # a wait loop with something other than a NOP as body
    bad = ((0x0C << 40) | (16 << 24) | 1).to_bytes(6, "little") + isa(0x140E, 1)
    with pytest.raises(ValueError):
        a.pmctl_program(kernel(load(), setb(1), store(), bad))


def test_reset_value_only_matters_for_bits_the_block_never_touches():
    k = kernel(load(), clr(0x3F), setb(0x12), store())
    assert a.pmctl_program(k, reset=0x3F).final == 0x12
    assert a.pmctl_program(k, reset=0x7C00 | 0x3F).final == 0x7C12


def test_pll_formulas_follow_the_datasheet_and_ee290():
    assert a.vco_hz(22.222e6, 18) == pytest.approx(799.992e6)
    assert a.cclk_hz(22.222e6, 18, 2) == pytest.approx(399.996e6)
    assert a.cclk_hz(25e6, 16, 2) == pytest.approx(400e6)  # datasheet: 25 MHz crystal, 16:1
    assert a.finput_hz(44.444e6, True) == pytest.approx(22.222e6)
    assert a.finput_hz(44.444e6, False) == pytest.approx(44.444e6)
    assert a.max_finput_hz(18) == pytest.approx(22.222222e6, rel=1e-7)
    with pytest.raises(ValueError):
        a.cclk_hz(1e6, 1, 3)


def test_chain_gives_nine_thousand_two_hundred_sixteen_cycles_per_frame():
    c = a.chain()
    assert c.frame_rate == 43402.34375
    assert c.master_half == 22_222_000.0
    assert c.cclk_over_f == 9216.0
    assert c.cclk_2148x == pytest.approx(399.996e6)
    assert c.vco_2148x <= a.VCO_MAX_HZ and c.cclk_2148x <= a.CCLK_MAX_HZ
    assert c.ideal_frame_rate == pytest.approx(43402.7778, abs=1e-4)
    assert c.ppm_vs_ideal == pytest.approx(10.0, abs=0.01)
    # a divider of 4 would halve the clock, 8 quarter it
    assert a.chain(plld=4).cclk_over_f == 4608.0
    assert a.chain(plld=8).cclk_over_f == 2304.0


def test_cgu_ctl_store_is_found_with_its_bit_set_immediate():
    bit_set = struct.pack("<3H", 0x1400, 0x0000, 0x1400)
    store_ctl = bytes([0x70, 0x11, 0x08, 0x31, 0x00, 0xD0])
    img = bytes(8) + bit_set + store_ctl + bytes(8)
    assert a.cgu_ctl_values(img) == [(14, 0x1400)]
    assert a.msel(0x1400) == 20
    assert a.msel(0x1400 | 1) == 20  # DF is not part of MSEL
    # another instruction before the store gives no value
    other = struct.pack("<3H", 0x1420, 0, 0x1400)
    assert a.cgu_ctl_values(other + store_ctl) == [(6, None)]
    assert a.cgu_ctl_values(bytes(64)) == []


def test_clock_constants_lists_candidates_and_ignores_the_timer_clock():
    blob = struct.pack("<5I", 0, 44_444_000, a.ARM_TIMER_CLOCK_HZ, 0x4C29_8A58, 5)
    assert a.word_hits(blob, a.ARM_TIMER_CLOCK_HZ) == [8]
    assert a.clock_constants(blob) == {"int 44444000": [4], "float 4.4444e+07": [12]}
    assert a.clock_constants(struct.pack("<2I", 1, 2)) == {}
    assert a.word_hits(b"\x01\x02\x03", 0) == []  # a tail shorter than a word is ignored


def test_main_prints_each_report_and_fails_on_a_missing_hit(tmp_path, capsys):
    code = tmp_path / "code.bin"
    code.write_bytes(struct.pack("<3I", 0, 0x47298A58, 1))
    assert a.main(["arm", str(code)]) == 0
    out = capsys.readouterr().out
    assert "pool 0xc0000004" in out and "other clock constants: none" in out
    empty = tmp_path / "empty.bin"
    empty.write_bytes(bytes(16))
    assert a.main(["arm", str(empty)]) == 1

    k = tmp_path / "k.bin"
    k.write_bytes(kernel(load(), clr(0x13F), setb(0x12), store(), wait(16)))
    assert a.main(["pll", str(k), str(k)]) == 0
    assert "PLLM = 18: yes" in capsys.readouterr().out
    other = tmp_path / "o.bin"
    other.write_bytes(kernel(load(), clr(0x13F), setb(0x10), store()))
    assert a.main(["pll", str(k), str(other)]) == 1
    assert a.main(["pll", str(other)]) == 1  # PLLM 16

    sram = tmp_path / "s.bin"
    sram.write_bytes(
        struct.pack("<3H", 0x1400, 0, 0x1400) + bytes([0x70, 0x11, 0x08, 0x31, 0x00, 0xD0])
    )
    assert a.main(["cgu", str(sram)]) == 0
    assert "MSEL = 20" in capsys.readouterr().out
    assert a.main(["cgu", str(empty)]) == 1

    assert a.main(["chain"]) == 0
    out = capsys.readouterr().out
    assert "9216.0000 cycles per frame" in out and "+10.00 ppm" in out


def test_the_tool_and_the_rust_clock_module_agree_on_the_shared_constants():
    """`tools/audio_clock.py` and `crates/nord-sharc/src/audio_clock.rs` keep one copy each of the
    PLL numbers; this fails when only one side changes."""
    import re

    path = os.path.join(
        os.path.dirname(__file__), "..", "..", "crates", "nord-sharc", "src", "audio_clock.rs"
    )
    with open(path, encoding="utf-8") as f:
        src = f.read()

    def const(name: str) -> float:
        m = re.search(rf"pub const {name}: (?:u32|f64) = ([0-9_.e]+);", src)
        assert m, name
        return float(m.group(1).replace("_", ""))

    assert const("PLL2148X_PLLM") == a.EXPECTED_PLLM
    assert const("PLL2148X_VCO_MAX_HZ") == a.VCO_MAX_HZ
    assert const("PLL2148X_CCLK_MAX_HZ") == a.CCLK_MAX_HZ
    assert const("PLL2148X_PLLD") == a.EXPECTED_PLLD
