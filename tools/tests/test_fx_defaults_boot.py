"""Unit tests for tools/fx_defaults_boot.py."""

import struct

import fx_defaults_boot as fb


def w(x: float) -> str:
    return hex(struct.unpack("<I", struct.pack("<f", x))[0])


def row(dm: int, word: str, core: int = 1) -> dict:
    return {"chip": "FX", "core": core, "dm": hex(dm), "w2": word}


def test_comp_amount_is_recovered_from_the_threshold_word():
    i1 = 0xB0168
    fx = [
        row(i1 - 0x20, fb.CMP_MARK),
        row(i1 - 0x1C, w(4.2006)),
        row(i1 - 0x1B, w(-36.0 * 95 / 127)),
    ]
    assert fb.comp_amounts(fx) == {95}


def test_reverb_amount_is_found_by_its_wet_word(tmp_path):
    t = tmp_path / "rvb.csv"
    t.write_text("id,value,dry_word,wet_word\nx,0,1,0\nx,38,1,1041936640\nx,64,1,12345\n")
    fx = [row(0xB27FA, hex(1041936640))]
    assert fb.reverb_amounts(fx, t) == {38}


def test_f32_round_trips():
    assert fb.f32(0x3F800000) == 1.0


def test_load_fx_keeps_only_fx_rows(tmp_path):
    p = tmp_path / "log.jsonl"
    p.write_text('{"chip": "FX", "core": 1}\n{"chip": "SMP"}\n')
    assert len(fb.load_fx(p)) == 1


def test_delay_amounts_are_recovered_from_boot_instances():
    i1 = 0xC1D0A
    fx = [
        row(i1 + 0x24, fb.DLY_CLAMP_HI),
        row(i1 + 0x25, fb.DLY_CLAMP_LO),
        row(i1 - 0x1B, w(1.0)),
        row(i1 + 0x4, w(1.0)),
        row(i1 - 0x1A, w(64.0 / 127.0)),
        row(i1 - 0x19, w(64.0 / 127.0)),
    ]
    assert fb.delay_amounts(fx) == ({64}, {64})


def test_delay_amounts_invert_non_center_mix_and_feedback():
    i1 = 0xC1D50
    fx = [
        row(i1 + 0x24, fb.DLY_CLAMP_HI),
        row(i1 + 0x25, fb.DLY_CLAMP_LO),
        row(i1 - 0x1B, w((32.0 / 64.0) ** 2)),
        row(i1 + 0x4, w(1.0)),
        row(i1 - 0x1A, w(96.0 / 127.0)),
    ]
    assert fb.delay_amounts(fx) == ({32}, {96})
