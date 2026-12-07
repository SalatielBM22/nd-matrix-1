import census_level_law as ll


def row(entry: str, tap: str, gap: float | None) -> dict:
    return {
        "entry": entry, "tap": tap, "gap_db": gap, "tap_db": gap, "native_held_peak_db": 0.0,
    }  # fmt: skip


def layers(**lv: tuple[float, float]) -> dict:
    return {"layers": {n: {"gain": g, "level": x} for n, (g, x) in lv.items()}}


def test_layer_gain_laws():
    e = layers(synth_a=(1.0, 0.5), synth_b=(0.0, 1.0), synth_c=(1.0, 0.0), piano_a=(1.0, 1.0))
    assert ll.layer_gain(e, "pno2", None) == 1.0
    assert ll.layer_gain(e, "pno2", 1) == 0.5
    assert ll.layer_gain(e, "pno2", 2) == 0.25
    assert ll.layer_gain(e, "smp", 2) == 1.0
    assert ll.layer_gain({}, "pno2", 2) == 0.0


def test_spread_and_host_scale():
    s = ll.spread([0.0, 1.0, 2.0, 3.0], corr=0.9)
    assert s["n"] == 4 and s["median"] == 1.5 and s["sd"] < ll.SPREAD_DB
    assert ll.is_host_scale(s)
    assert not ll.is_host_scale(ll.spread([0.0, 1.0, 2.0, 3.0], corr=0.2))  # small spread, no level
    assert not ll.is_host_scale(ll.spread([0.0, 1.0, 2.0, 3.0]))
    wide = ll.spread([-20.0, 0.0, 20.0, 0.0, 10.0])
    assert not ll.is_host_scale(wide)
    assert ll.spread([1.0])["sd"] is None and not ll.is_host_scale(ll.spread([1.0]))


def test_law_table_removes_the_layer_gain():
    # tap 6 dB over native at level 0.5 (linear): the 'lin' law removes exactly 6.02 dB of it
    ex = {
        "a": layers(synth_a=(1.0, 0.5)),
        "b": layers(synth_a=(1.0, 0.25)),
        "c": layers(synth_a=(1.0, 1.0)),
    }
    rows = [
        row("a", "pno2", 10.0),
        row("b", "pno2", 10.0),
        row("c", "pno2", 10.0),
        row("z", "pno2", None),
    ]
    t = ll.law_table(rows, ex)
    assert t["pno2"]["none"]["n"] == 3 and t["pno2"]["none"]["sd"] == 0.0
    # tap x level lowers the gap: 10 - 6.02 (level 0.5), 10 - 12.04 (0.25), 10.0 (1.0)
    assert abs(t["pno2"]["lin"]["median"] - (10.0 - 6.0206)) < 1e-3
    assert t["pno2"]["lin"]["sd"] > 0.0


def test_smp_ring_takes_layer_a_only():
    e = layers(piano_a=(1.0, 0.5), piano_b=(1.0, 1.0))
    assert ll.layer_gain(e, "smp", 2) == 0.25


def test_corr():
    assert abs(ll.corr([1.0, 2.0, 3.0], [2.0, 4.0, 6.0]) - 1.0) < 1e-9
    assert ll.corr([1.0, 1.0, 1.0], [1.0, 2.0, 3.0]) is None and ll.corr([1.0], [1.0]) is None


def test_sy_saturated_counts_the_common_peak():
    recs = [{"audio": {"sy": {"peak": 0.053942}}}] * 3 + [
        {"audio": {"sy": {"peak": 0.0}}},
        {"audio": None},
        {"audio": {"sy": {"peak": 0.07}}},
    ]
    assert ll.sy_saturated(recs) == (3, 4)
    assert ll.sy_saturated([]) == (0, 0)


def test_md_lists_every_law():
    t = {"smp": {k: ll.spread([0.0, 1.0, 2.0]) for k in ll.LAWS}}
    text = ll.md(t, (3, 4))
    assert text.count("| smp |") == 3 and "3 of 4" in text
