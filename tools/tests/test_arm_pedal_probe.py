"""Unit tests for tools/arm_pedal_probe.py (pure helpers, no firmware, no unicorn)."""

from __future__ import annotations

import math

import arm_pedal_probe as pp
import arm_piano_keyup as pk
import pytest


def test_parse_step_roundtrip_and_validation() -> None:
    assert pp.parse_step("cc:64:127:300") == pp.Step("cc", 64, 127, 300)
    assert pp.parse_step("on:60:90:200") == pp.Step("on", 60, 90, 200)
    for bad in ["cc:64:127", "foo:1:2:3", "cc:200:1:5", "cc:1:2:0", "on:a:b:c"]:
        with pytest.raises(ValueError):
            pp.parse_step(bad)


def test_step_bytes_are_channel_zero_midi() -> None:
    assert pp.step_bytes(pp.Step("cc", 66, 127, 1)) == bytes([0xB0, 66, 127])
    assert pp.step_bytes(pp.Step("on", 60, 90, 1)) == bytes([0x90, 60, 90])
    assert pp.step_bytes(pp.Step("off", 60, 33, 1)) == bytes([0x80, 60, 0])


def test_sustain_law_preset_sweeps_up_full_value_up() -> None:
    steps = pp.preset("sustain-law:100")
    assert [(s.kind, s.a, s.b) for s in steps] == [
        ("on", 60, 90),
        ("cc", 64, 100),
        ("cc", 64, 127),
        ("cc", 64, 100),
        ("cc", 64, 0),
    ]


def test_soft_and_plain_presets_differ_only_by_the_pedal_step() -> None:
    soft, plain = pp.preset("soft:90:72"), pp.preset("plain:90:72")
    assert soft[0] == pp.Step("cc", 67, 127, 12)
    assert soft[1:] == plain == [pp.Step("on", 72, 90, 300)]
    assert pp.preset("soft:30")[1].a == 60
    assert pp.preset("soft-cc:63")[0] == pp.Step("cc", 67, 63, 12)


def test_sostenuto_presets_place_the_pedal_around_the_note() -> None:
    before = pp.preset("sostenuto:66:before")
    after = pp.preset("sostenuto:66:after")
    two = pp.preset("sostenuto:100:two")
    assert before[0].kind == "cc" and before[1].kind == "on"
    assert after[0].kind == "on" and after[1] == pp.Step("cc", 66, 66, 100)
    assert [s.a for s in two if s.kind == "on"] == [60, 64]
    assert two[1].b == 100 and two[-1] == pp.Step("cc", 66, 0, 1500)
    with pytest.raises(ValueError):
        pp.preset("nope:1")


def test_level_steps_counts_sixtieths_of_an_octave() -> None:
    assert pp.level_steps(1.0, 1.0) == 0
    assert pp.level_steps(1.0, 2 ** (-30 / 60)) == 30
    # measured pairs (docs/research/pedals-firmware.md s4): velocity 60 and 30
    assert pp.level_steps(0.200731, 0.141938) == 30
    assert pp.level_steps(0.0863695, 0.0544094) == 40
    with pytest.raises(ValueError):
        pp.level_steps(0.0, 1.0)


def test_steps_to_db_matches_six_db_per_octave() -> None:
    assert pp.steps_to_db(60) == pytest.approx(-6.0206, abs=1e-3)
    assert pp.steps_to_db(0) == 0
    assert math.isclose(pp.steps_to_db(30), pp.steps_to_db(60) / 2)


def ev(kind: str, tau: float | None = None) -> pk.Event:
    return pk.Event(1, kind, 80, tau_ms=tau)


def test_summarize_names_the_phase() -> None:
    assert pp.summarize([]) == "none"
    assert pp.summarize([ev("ramp")]) == "ramp"
    assert pp.summarize([ev("release", 2.2)]) == "damp"
    assert pp.summarize([ev("release", 44.0), ev("start")]) == "start"
    assert pp.summarize([ev("release", 44.0)]) == "release"
    assert pp.summarize([ev("hold"), ev("release", 2.2)]) == "hold"
