import lle_census_routing as r


def lay(*pairs):
    return [{"name": n, "kind": k} for n, k in pairs]


def test_a_piano_layer_routes_to_smp_key():
    assert r.scenario_for(lay(("piano_a", "piano")))[0] == "smp-key"
    assert r.scenario_for(lay(("piano_b", "piano"), ("synth_a", "Analog")))[0] == "smp-key"


def test_piano_wins_over_a_layer_a_sample():
    # 5 factory programs are piano A plus a Sample on A: the piano lane is the one without a path
    assert r.scenario_for(lay(("piano_a", "piano"), ("synth_a", "Sample")))[0] == "smp-key"


def test_a_layer_a_sample_without_piano_routes_to_sy_key():
    assert r.scenario_for(lay(("synth_a", "Sample")))[0] == "sy-key"
    assert r.scenario_for(lay(("synth_a", "Sample"), ("synth_b", "Analog")))[0] == "sy-key"


def test_samples_on_b_or_c_only_stay_on_pno_key():
    # SY words 2 to 5 are not routed (ns4-jejc): sy-key would play nothing for them
    assert r.scenario_for(lay(("synth_b", "Sample")))[0] == "pno-key"
    assert r.scenario_for(lay(("synth_c", "Sample"), ("organ_a", "B3")))[0] == "pno-key"


def test_organ_and_synth_stay_on_pno_key_and_no_layers_too():
    assert r.scenario_for(lay(("organ_a", "B3")))[0] == "pno-key"
    assert r.scenario_for(lay(("synth_a", "Analog")))[0] == "pno-key"
    assert r.scenario_for([])[0] == "pno-key"


def test_every_route_gives_a_reason():
    for layers in ([], lay(("piano_a", "piano")), lay(("synth_a", "Sample"))):
        assert r.scenario_for(layers)[1]


def test_ticks_follow_the_scenario():
    assert r.ticks_for("smp-key") == 6000
    assert r.ticks_for("sy-key") == r.ticks_for("pno-key") == 12000


def test_piano_member_is_read_from_the_render_patch_log():
    log = (
        'Peak amplitude: 0.1\nSounds: ProgramSoundRefs { piano_a: Some("Piano/Grand/Astoria '
        'Grand Lrg 6.1.npno"), piano_b: None, synth_a: None, synth_b: None, synth_c: None }\n'
    )
    assert r.piano_member(log) == "Piano/Grand/Astoria Grand Lrg 6.1.npno"
    assert r.piano_member("Sounds: ProgramSoundRefs { piano_a: None, piano_b: None }") is None
    assert r.piano_member("no sounds line") is None


def test_selected_entries_filters_the_cause_csv_by_primary(tmp_path):
    p = tmp_path / "c.csv"
    p.write_text("entry,primary\nA.ns4p,piano\nB.ns4p,scenario\nC.ns4p,synth_tap\n")
    assert r.selected_entries(p, {"piano"}) == ["A.ns4p"]
    assert r.selected_entries(p, {"piano", "scenario"}) == ["A.ns4p", "B.ns4p"]
