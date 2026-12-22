"""Unit tests for tools/arm_morph_compare.py (synthetic census and engine rows)."""

from __future__ import annotations

import json
from pathlib import Path

import arm_morph_compare as cmp
import pytest


def test_engine_instances_follow_the_store_maps() -> None:
    assert cmp.engine_instances("common", "Edt_SynCom_kLayerLevelSynB") == (5,)
    assert cmp.engine_instances("synth6", "Edt_Syn_kFltFreq") == (2,)
    assert cmp.engine_instances("piano2", "Edt_Pno_kX") == (0,)
    assert cmp.engine_instances("organ1", "Edt_Org_kDrawbar1") == (1,)
    assert cmp.engine_instances("fx0", "Edt_Effects_kDlyMix") == (4,)
    assert cmp.engine_instances("fx3", "Edt_Effects_kDlyMix") == (0, 1)
    assert cmp.engine_instances("fx5", "Edt_Effects_kDlyMix") == (3,)


def test_classify_allows_one_step() -> None:
    assert cmp.classify([10, 0, 0], (10.9, 0.0, 0.0)) == "same"
    assert cmp.classify([10, 0, 0], (12.0, 0.0, 0.0)) == "differs"
    assert cmp.classify([10, 0, 0], None) == "missing"


RECORDS = [
    {
        "program": "p",
        "cells": [
            ["synth4", "Edt_Syn_kFltFreq", 50, 10, 0, 0],
            ["synth5", "Edt_Syn_kFltFreq", 50, 20, 0, 0],
            ["fx0", "Edt_Effects_kDlyMix", 0, 38, 0, 0],
            ["fx6", "Edt_Effects_kDlyMix", 0, 38, 0, 0],
            ["organ0", "Edt_Org_kDrawbar1", 8, -8, 0, 0],
        ],
    },
    {"program": "q", "error": "boom"},
]


def engine_file(tmp_path: Path) -> Path:
    path = tmp_path / "engine.csv"
    path.write_text(
        "program,name,instance,wheel,at,pedal\n"
        "p,Edt_Syn_kFltFreq,0,10,0,0\n"
        "p,Edt_Syn_kFltFreq,1,5,0,0\n"
        "p,Edt_Effects_kDlyMix,4,38,0,0\n"
        "p,Edt_Effects_kRvbAmt,2,1,0,0\n",
        "utf-8",
    )
    return path


def test_compare_counts_a_program_once_in_its_worst_class(tmp_path: Path) -> None:
    out = cmp.compare(RECORDS, cmp.load_engine(engine_file(tmp_path)))
    assert out["Edt_Syn_kFltFreq"] == {"same": set(), "differs": {"p"}, "missing": set()}
    assert out["Edt_Effects_kDlyMix"]["same"] == {"p"}
    assert out["Edt_Org_kDrawbar1"]["missing"] == {"p"}


def test_engine_only_lists_depths_without_a_firmware_cell(tmp_path: Path) -> None:
    engine = cmp.load_engine(engine_file(tmp_path))
    assert cmp.engine_only(RECORDS, engine) == {"Edt_Effects_kRvbAmt": {"p"}}


def test_main_prints_the_table(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    census = tmp_path / "census.jsonl"
    census.write_text("".join(json.dumps(r) + "\n" for r in RECORDS), "utf-8")
    assert cmp.main([str(census), str(engine_file(tmp_path))]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[0].split() == ["parameter", "programs", "same", "differs", "missing"]
    assert lines[1].split() == ["Edt_Effects_kDlyMix", "1", "1", "0", "0"]
    assert lines[-1] == "engine only: Edt_Effects_kRvbAmt in 1 programs"
