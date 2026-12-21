import json

import fw_parity_audit as fa


def prog(entry, d_rms, d_cent, scene=("piano", "synth"), base_rms=-20.0, over=0):
    census = {
        "scene_1": {s: s in scene for s in ("organ", "piano", "synth")},
        "scene_2": {"organ": False, "piano": False, "synth": False},
    }
    var = {
        "d_rms_db": d_rms,
        "d_centroid_hz": d_cent,
        "d_max_band_db": abs(d_rms) * 2,
        "over_0dbfs": over,
        "non_finite": 0,
    }
    return {
        "entry": entry,
        "census": census,
        "base": {"rms_db": base_rms, "peak_db": -3.0, "over_0dbfs": 0, "non_finite": 0},
        "variants": {"flag_a": var},
        "rates": {"44100": {"d_rms_db": d_rms, "d_centroid_hz": d_cent}},
        "velocities": {"40": {"d_rms_db": -8.0}, "127": {"d_rms_db": 2.0}},
    }


def test_family_joins_enabled_sections():
    assert fa.family(prog("a", 0, 0, scene=("organ", "synth"))) == "organ+synth"
    assert fa.family(prog("a", 0, 0, scene=())) == "none"


def test_over_uses_rms_or_centroid_threshold():
    assert fa.over({"d_rms_db": 3.5, "d_centroid_hz": 0})
    assert fa.over({"d_rms_db": 0.1, "d_centroid_hz": -600})
    assert not fa.over({"d_rms_db": 2.9, "d_centroid_hz": 400})
    assert fa.moved({"d_rms_db": 0.1, "d_centroid_hz": 0})
    assert not fa.moved({"d_rms_db": 0.01, "d_centroid_hz": 1})


def test_variant_row_counts_moved_and_over_and_skips_silent_programs():
    ps = [
        prog("p1", 4.0, 0),
        prog("p2", 0.5, 0),
        prog("p3", 0.0, 0),
        prog("p4", 9.0, 0, base_rms=-200),
    ]
    row = fa.variant_row("flag_a", ps)
    assert (row["programs"], row["moved"], row["over"]) == (3, 2, 1)
    assert row["over_by_family"] == {"piano+synth": 1}
    assert row["worst"][0]["entry"] == "p1"
    assert row["max_abs_rms_db"] == 4.0


def test_variant_row_flags_new_clipping_and_panics():
    p = prog("p1", 1.0, 0, over=7)
    p["variants"]["flag_b"] = {"panic": "boom"}
    assert fa.variant_row("flag_a", [p])["new_over_0dbfs"] == 1
    assert fa.variant_row("flag_b", [p])["panics"] == 1


def test_rates_and_velocities_and_health():
    ps = [prog("p1", 2.0, 0), prog("p2", 0.1, 10)]
    r = fa.rate_rows(ps)[0]
    assert (r["rate_hz"], r["programs"], r["flagged"]) == (44100.0, 2, 1)
    v = {(x["family"], x["velocity"]): x for x in fa.velocity_rows(ps)}
    assert v[("piano+synth", 40)]["median_d_rms_db"] == -8.0
    ps[0]["base"]["over_0dbfs"] = 12
    ps[1]["base"]["at_full_scale"] = 30
    h = fa.health(ps)
    assert h["over_0dbfs_programs"] == 1
    assert h["at_full_scale_programs"] == 1 and h["worst_at_full_scale"][0]["samples"] == 30
    assert h["at_full_scale_by_family"] == {"piano+synth": 1}


def test_summarize_sorts_by_over_count():
    ps = [prog("p1", 4.0, 0)]
    ps[0]["variants"]["flag_b"] = {"d_rms_db": 0.2, "d_centroid_hz": 0, "d_max_band_db": 0.4}
    s = fa.summarize(ps)
    assert [r["id"] for r in s["variants"]] == ["flag_a", "flag_b"]


def test_hw_spec_matches_scope_to_the_clip_engine(tmp_path):
    segs = {
        "video": "x",
        "segments": [
            {
                "id": "organ_b3",
                "entry": "e",
                "engine": "organ B3",
                "at_s": 1,
                "duration_s": 2,
                "variants": [],
            },
            {
                "id": "piano_dry",
                "entry": "f",
                "engine": "piano Grand",
                "at_s": 1,
                "duration_s": 2,
                "variants": [],
            },
        ],
    }
    variants = [
        {"id": "tone", "scope": "organ", "args": ["--tone-source", "firmware"]},
        {"id": "slew", "scope": "piano", "args": ["--piano-slew-fw"]},
        {"id": "fx", "scope": "fx", "args": ["--pump-clock-law"]},
    ]
    spec = fa.hw_spec(segs, variants, ["organ_b3", "piano_dry"])
    labels = {s["id"]: [v["label"] for v in s["variants"]] for s in spec["segments"]}
    assert labels["organ_b3"] == ["default", "tone", "fx"]
    assert labels["piano_dry"] == ["default", "slew", "fx"]


def test_main_summary_and_hw_spec_round_trip(tmp_path):
    sweep = tmp_path / "s.jsonl"
    sweep.write_text(json.dumps(prog("p1", 4.0, 0)) + "\n", encoding="utf-8")
    out = tmp_path / "o.json"
    assert fa.main(["summary", str(sweep), "--out", str(out)]) == 0
    assert json.loads(out.read_text())["programs"] == 1
    seg = tmp_path / "seg.json"
    seg.write_text(
        json.dumps(
            {
                "segments": [
                    {
                        "id": "s",
                        "entry": "e",
                        "engine": "synth",
                        "at_s": 1,
                        "duration_s": 2,
                        "variants": [],
                    }
                ]
            }
        )
    )
    var = tmp_path / "v.json"
    var.write_text(json.dumps([{"id": "x", "scope": "synth", "args": ["--a"]}]))
    o2 = tmp_path / "spec.json"
    assert (
        fa.main(
            [
                "hw-spec",
                "--segments",
                str(seg),
                "--variants",
                str(var),
                "--ids",
                "s",
                "--out",
                str(o2),
            ]
        )
        == 0
    )
    assert json.loads(o2.read_text())["segments"][0]["variants"][1]["label"] == "x"


def test_count_tags_counts_each_tag_once_per_line_and_flags_audio_files():
    lines = [
        "crates/nord-core/src/fx/a.rs:3:/// ASSUMED: x, ASSUMED again, VERIFIED elsewhere",
        "crates/nord-core/src/fx/a.rs:9:// EMPIRICAL fit",
        "crates/nord-core/src/cbin/b.rs:1:// ASSUMED field",
    ]
    rows = {r["file"].split("/")[-1]: r for r in fa.count_tags(lines)}
    assert (rows["a.rs"]["ASSUMED"], rows["a.rs"]["VERIFIED"], rows["a.rs"]["EMPIRICAL"]) == (
        1,
        1,
        1,
    )
    assert rows["a.rs"]["audio_path"] is True
    assert rows["b.rs"]["audio_path"] is False


def test_main_provenance_writes_a_csv(tmp_path, monkeypatch):
    monkeypatch.setattr(
        fa, "git_grep_tags", lambda root="": ["crates/nord-core/src/synth/x.rs:1:// ASSUMED"]
    )
    out = tmp_path / "p.csv"
    assert fa.main(["provenance", "--out", str(out)]) == 0
    assert out.read_text().splitlines()[1] == "crates/nord-core/src/synth/x.rs,0,0,1,1"


def test_hw_gaps_reference_the_default_variant_of_each_clip():
    res = {
        "segments": [
            {
                "id": "c",
                "variants": [
                    {"label": "default", "score": 2.0, "rms_delta_db": 1.0},
                    {"label": "x", "score": 3.5, "rms_delta_db": -4.0},
                ],
            }
        ]
    }
    g = fa.hw_gaps(res)
    assert g["default"]["c"] == {"score": 2.0, "rms_delta_db": 1.0}
    assert g["x"]["c"]["d_score"] == 1.5 and g["x"]["c"]["rms_delta_db"] == -4.0


def test_program_rows_keep_only_moving_flags_of_audible_programs():
    ps = [prog("p1", 4.0, 0), prog("p2", 0.0, 0), prog("p3", 9.0, 0, base_rms=-200)]
    rows = fa.program_rows(ps)
    assert [(r["entry"], r["variant"]) for r in rows] == [("p1", "flag_a")]


def test_main_table_merges_inventory_and_hardware_gaps(tmp_path):
    sweep = tmp_path / "s.jsonl"
    sweep.write_text(json.dumps(prog("p1", 4.0, 0)) + "\n", encoding="utf-8")
    var = tmp_path / "v.json"
    var.write_text(
        json.dumps([{"id": "flag_a", "scope": "synth", "args": ["--a"], "evidence": "VERIFIED"}])
    )
    hw = tmp_path / "h.json"
    hw.write_text(
        json.dumps(
            {
                "segments": [
                    {
                        "id": "c",
                        "variants": [
                            {"label": "default", "score": 1.0, "rms_delta_db": 0.0},
                            {"label": "flag_a", "score": 2.0, "rms_delta_db": 1.0},
                        ],
                    }
                ]
            }
        )
    )
    out, csv = tmp_path / "t.json", tmp_path / "t.csv"
    args = [
        "table",
        str(sweep),
        "--variants",
        str(var),
        "--hw",
        str(hw),
        "--out",
        str(out),
        "--csv",
        str(csv),
        "--chord",
        str(sweep),
        "--stress",
        str(sweep),
    ]
    assert fa.main(args) == 0
    row = json.loads(out.read_text())["variants"][0]
    assert row["scope"] == "synth" and row["hw_clips"]["c"]["d_score"] == 1.0
    assert "stress_11_notes_v127" in json.loads(out.read_text())["health"]
    assert csv.read_text().splitlines()[1].startswith("p1,piano+synth,flag_a,4.0")


def test_percentile_is_nearest_rank_at_integral_ranks():
    xs = [float(i) for i in range(1, 21)]
    assert fa.percentile(xs, 0.95) == 19.0
    assert fa.percentile(xs, 1.0) == 20.0
    assert fa.percentile(xs, 0.0) == 1.0
    assert fa.percentile([], 0.5) == 0.0


def test_rate_and_velocity_rows_report_panics_and_health_of_failed_renders():
    ps = [prog("p1", 2.0, 0), prog("p2", 2.0, 0)]
    ps[0]["rates"]["44100"] = {"panic": "boom"}
    ps[1]["rates"]["44100"]["non_finite"] = 3
    ps[0]["velocities"]["40"] = {"panic": "boom"}
    r = fa.rate_rows(ps)[0]
    assert (r["panics"], r["non_finite_renders"], r["programs"]) == (1, 1, 1)
    v = {(x["family"], x["velocity"]): x for x in fa.velocity_rows(ps)}
    assert v[("piano+synth", 40)]["panics"] == 1


def test_velocity_row_survives_when_every_render_panicked():
    ps = [prog("p1", 2.0, 0)]
    ps[0]["velocities"]["40"] = {"panic": "boom"}
    row = [x for x in fa.velocity_rows(ps) if x["velocity"] == 40][0]
    assert row["panics"] == 1 and row["median_d_rms_db"] is None


def test_hw_spec_gives_a_mixed_clip_the_scopes_of_every_family():
    segs = {
        "segments": [
            {
                "id": "m",
                "entry": "e",
                "engine": "organ Pipe2 (+ synth section on)",
                "at_s": 1,
                "duration_s": 2,
                "variants": [],
            },
        ]
    }
    variants = [
        {"id": "tone", "scope": "organ", "args": ["--a"]},
        {"id": "env", "scope": "synth", "args": ["--b"]},
        {"id": "slew", "scope": "piano", "args": ["--c"]},
    ]
    labels = [v["label"] for v in fa.hw_spec(segs, variants, ["m"])["segments"][0]["variants"]]
    assert labels == ["default", "tone", "env"]


def test_table_keeps_the_full_primary_health_and_quotes_csv_fields(tmp_path):
    p = prog('Program/Bank A/Keys, "Pad".ns4p', 4.0, 0)
    p["base"]["non_finite"] = 2
    sweep = tmp_path / "s.jsonl"
    sweep.write_text(json.dumps(p) + "\n", encoding="utf-8")
    var = tmp_path / "v.json"
    var.write_text(json.dumps([{"id": "flag_a", "scope": "synth", "args": [], "evidence": "X"}]))
    out, csv_path = tmp_path / "t.json", tmp_path / "t.csv"
    assert (
        fa.main(
            ["table", str(sweep), "--variants", str(var), "--out", str(out), "--csv", str(csv_path)]
        )
        == 0
    )
    assert json.loads(out.read_text())["health"]["primary_sweep"]["non_finite"] == [p["entry"]]
    import csv as _csv

    rows = list(_csv.reader(csv_path.read_text().splitlines()))
    assert len(rows[1]) == 6 and rows[1][0] == p["entry"]


def test_velocity_rows_keep_a_silenced_render_level_loss():
    p = prog("p", 0.0, 0)
    p["velocities"] = {"40": {"d_rms_level_only_db": -120.0}}
    rows = fa.velocity_rows([p])
    assert rows and rows[0]["min_d_rms_db"] == -120.0


def test_variant_and_rate_rows_keep_a_silenced_render_level_loss():
    p = prog("p1", 0.0, 0)
    p["variants"]["flag_a"] = {"d_rms_level_only_db": -90.0}
    p["rates"] = {"96000": {"d_rms_level_only_db": -90.0}}
    row = fa.variant_row("flag_a", [p])
    assert (row["programs"], row["moved"], row["over"]) == (1, 1, 1)
    assert row["max_abs_rms_db"] == 90.0
    rate = fa.rate_rows([p])[0]
    assert (rate["programs"], rate["flagged"]) == (1, 1)
    assert rate["worst"][0]["d_rms_db"] == -90.0


def test_missing_centroid_is_unavailable_not_zero():
    p = prog("p1", 0.0, 0)
    q = prog("p2", 0.0, 0)
    p["rates"] = {"96000": {"d_rms_level_only_db": -90.0}}
    q["rates"] = {"96000": {"d_rms_db": 2.0, "d_centroid_hz": 400.0}}
    rate = fa.rate_rows([p, q])[0]
    assert rate["median_abs_centroid_hz"] == 400.0
    assert {w["entry"]: w["d_centroid_hz"] for w in rate["worst"]} == {"p1": None, "p2": 400.0}
    assert fa.rate_rows([p])[0]["median_abs_centroid_hz"] is None
    p["variants"]["flag_a"] = {"d_rms_level_only_db": -90.0}
    assert fa.variant_row("flag_a", [p])["worst"][0]["d_centroid_hz"] is None
