"""Unit tests for tools/lle_controller_laws.py (synthetic renders)."""

from __future__ import annotations

import lle_census_audio as au
import lle_controller_laws as cl
import lle_full_census as fc
import numpy as np
import pytest
from test_lle_census_audio import FRAMES, tone, write_wav


def test_every_case_has_a_baseline_with_the_same_note() -> None:
    all_cases = cl.cases()
    for name, (metric, base, events) in all_cases.items():
        if not metric:
            assert name in ("long", "short")
            continue
        assert events[: len(all_cases[base][2])] == all_cases[base][2], name
        assert len(events) == len(all_cases[base][2]) + 1


def test_the_oracle_gets_the_same_script() -> None:
    events = cl.cases()["bend_up"][2]
    assert fc.oracle_events(events) == [
        "--note-on",
        f"{fc.NOTE_ON}:{fc.NOTE}:{fc.VELOCITY}",
        "--note-off",
        f"{fc.NOTE_OFF}:{fc.NOTE}",
        "--bend",
        f"{cl.BEND}:16383",
    ]
    assert fc.oracle_events(["5:cc:7:64"]) == ["--cc", "5:7:64"]


def test_only_a_sample_program_gets_the_pitch_link() -> None:
    assert cl.oracle_extra({"engines": ["sample"]}) == ("--sy-pitch-link",)
    assert cl.oracle_extra({"engines": ["organ", "synth"]}) == ()


def rich(f0: float) -> np.ndarray:
    return tone(f0) + tone(2 * f0, 0.05) + tone(3 * f0, 0.03)


def test_a_two_semitone_bend_is_measured_in_cents() -> None:
    base = rich(261.6)[: FRAMES // 2]
    up = rich(261.6 * 2 ** (200 / 1200))[: FRAMES // 2]
    assert cl.pitch_shift_cents(up, base) == pytest.approx(200, abs=3)
    assert cl.pitch_shift_cents(base, base) == 0.0


def test_values_are_changes_against_the_baseline() -> None:
    assert cl.value_of("level_db", tone(gain=0.05), tone()) == pytest.approx(-6.02, abs=0.01)
    assert cl.value_of("level_db", tone(), tone(gain=0.0)) is None
    held = tone()
    held[au.frame_of_tick(cl.SHORT_OFF) :] = 0.0
    kept = tone()
    assert cl.value_of("tail_db", kept, held) > 30.0
    assert cl.value_of("cents", tone(), tone()) == 0.0


def test_measure_reads_both_sides(tmp_path) -> None:
    row = {"slug": "s", "engines": ["synth"]}
    for name, (metric, _, _) in cl.cases().items():
        for tag in ("", "-fw"):
            d = tmp_path / "native-cases" / f"{name}{tag}" / "native"
            d.mkdir(parents=True)
            write_wav(d / "s.wet.wav", tone(gain=0.05 if metric == "level_db" else 0.1))
    for name in ("long", "volume64"):
        wav, status = fc.paths(tmp_path, "s", f"wet-{name}")
        wav.parent.mkdir(exist_ok=True)
        write_wav(wav, tone())
        status.write_text('{"rc": 0}')
    lines = {line["case"]: line for line in cl.measure(tmp_path, row)}
    assert (lines["volume64"]["oracle"], lines["volume64"]["native"]) == ("0.0", "-6.0")
    assert lines["swell64"]["oracle"] == ""


def test_the_parser_wants_a_program_list() -> None:
    argv = ["--work", "w", "--lle-dir", "l", "--backup", "b", "--programs", "p", "--out", "o"]
    ns = cl.parser().parse_args(argv)
    assert ns.jobs == 4 and str(ns.programs) == "p"


def test_a_misspelt_program_is_reported() -> None:
    rows = [{"entry": "Program/Bank A/X.ns4p"}]
    assert cl.missing_programs("Program/Bank A/X.ns4p\n\n", rows) == []
    assert cl.missing_programs("Program/Bank A/x.ns4p\n", rows) == ["Program/Bank A/x.ns4p"]
