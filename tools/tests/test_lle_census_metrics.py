"""Unit tests for tools/lle_census_metrics.py (synthetic renders)."""

from __future__ import annotations

import csv
import json

import lle_census_metrics as cm
import lle_full_census as fc
from test_lle_census_audio import tone, write_wav


def measured(engines: str, **values: float) -> dict:
    row = dict.fromkeys(cm.FIELDS, "")
    row.update(slug=engines, engines=engines, config="fw", status="ok")
    for prefix in ("wet", "dry", "fx"):
        for m in cm.GAPS:
            row[f"{prefix}_{m}"] = str(values.get(f"{prefix}_{m}", 0.0))
    return row


def test_rank_puts_dry_gaps_on_the_sources_and_wet_only_gaps_on_the_effects() -> None:
    rows = [
        measured("synth"),
        measured("organ", wet_colour=9.0, dry_colour=9.0),
        measured("sample", wet_tail=30.0, fx_tail=30.0),
        dict(measured("piano"), status="oracle_silent"),
    ]
    ranked = {r["slug"]: r for r in cm.rank(rows)}
    assert ranked["synth"]["group"] == "within limits"
    assert (ranked["organ"]["group"], ranked["organ"]["cause"]) == ("sources: organ", "colour")
    assert (ranked["sample"]["group"], ranked["sample"]["cause"]) == ("effects", "tail")
    assert ranked["sample"]["rank"] == "1" and ranked["piano"]["rank"] == "4"
    assert ranked["piano"]["group"] == "oracle silent"


def test_level_is_relative_to_the_median_of_the_oracle_configuration() -> None:
    rows = [measured(str(i), wet_level=10.0, dry_level=10.0) for i in range(3)]
    rows.append(measured("loud", wet_level=19.0, dry_level=19.0))
    ranked = {r["slug"]: r for r in cm.rank(rows)}
    assert ranked["0"]["level_rel"] == "0.0"
    assert (ranked["loud"]["level_rel"], ranked["loud"]["cause"]) == ("9.0", "level")
    lone = dict(measured("x", wet_width=40.0), dry_level="")
    assert cm.rank([lone])[0]["group"] == "no dry pair"


def test_a_shifted_sample_layer_is_an_oracle_limit_not_a_source_gap() -> None:
    far = dict(measured("s", wet_colour=30.0), flags="sample_octave")
    (row,) = cm.rank([far])
    assert (row["group"], row["cause"]) == ("oracle limit: sample octave", "")
    assert cm.flags_of({"engines": ["sample"], "sample_octave": True}) == "sample_octave"


def test_flags_name_what_is_not_compared() -> None:
    row = {"engines": ["piano", "synth"], "sample_stand_in": True, "transpose": 2}
    assert cm.flags_of(row) == "sample_stand_in piano_not_compared transpose"
    assert cm.flags_of({"engines": ["piano"]}) == ""


def test_effect_table_reads_only_the_programs_with_one_effect_kind() -> None:
    rows = [
        dict(measured("a", fx_colour=2.0), fx="syn1:rvb syn2:rvb"),
        dict(measured("b", fx_colour=4.0), fx="pno1:rvb"),
        dict(measured("c", fx_colour=9.0), fx="syn1:amp,rvb"),
        dict(measured("d"), fx=""),
    ]
    assert cm.effect_kinds("syn1:dly,rvb pno1:rvb") == {"dly", "rvb"}
    assert cm.effect_table(rows)[2:] == ["| rvb | 2 | 0.0 | 3.0 | 0.0 | 0.0 |"]


def test_measure_writes_a_row_per_program_and_report_reads_it(tmp_path, capsys) -> None:
    work = tmp_path / "w"
    (work / "native").mkdir(parents=True)
    (work / "lle").mkdir()
    index = [
        {"slug": "a", "engines": ["synth"], "fx": "", "master_compressor": 0},
        {"slug": "b", "engines": ["synth"], "fx": "syn1:rvb", "master_compressor": 0},
        {"entry": "c", "error": "bad"},
    ]
    (work / "index.jsonl").write_text("".join(json.dumps(r) + "\n" for r in index))
    for slug in ("a", "b"):
        for v in ("wet", "dry"):
            write_wav(work / "native" / f"{slug}.{v}.wav", tone(gain=0.2))
    wav, status = fc.paths(work, "a", "wet")
    write_wav(wav, tone())
    status.write_text('{"rc": 0}')
    out = tmp_path / "out.csv"
    assert cm.main(["measure", "--work", str(work), "--out", str(out)]) == 0
    with out.open(newline="") as f:
        rows = {r["slug"]: r for r in csv.DictReader(f)}
    # one oracle run serves a program without effects as wet and dry
    assert (rows["a"]["wet_level"], rows["a"]["dry_level"], rows["a"]["fx_level"]) == (
        "6.0",
        "6.0",
        "0.0",
    )
    assert rows["b"]["status"] == "oracle_failed"
    capsys.readouterr()
    assert cm.main(["report", "--csv", str(out), "--top", "1"]) == 0
    text = capsys.readouterr().out
    assert "| group | programs |" in text and "### within limits (1)" in text
