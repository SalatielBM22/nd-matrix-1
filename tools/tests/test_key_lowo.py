import json

import key_eval as ke
import key_lowo as kl
import key_rules as kr
import key_truth as kt
import pytest

RESULTS = ke.COMMITTED / "key_lowo_results.json"


def _window(wid, midi=60):
    return kt.TruthWindow(wid, "v", 0.0, 3.0, 40, 90, "ha88_overhead", (kt.TruthNote(midi, 1.0),))


def _data(wid, support):
    """One true event (midi 60) and one false one (midi 70) with the given video support."""
    events = [ke.audio_notes.NoteEvent(m, 1.0, 1.5, 1.0) for m in (60, 70)]
    times = [0.8 + i / 10 for i in range(5)]
    cands = [set() for _ in times]
    for i in range(round(support[0] * 5)):
        cands[i] = {60}
    for i in range(round(support[1] * 5)):
        cands[i] = cands[i] | {70}
    return kl.WindowData(_window(wid), events, times, cands)


def test_held_out_window_is_not_used_to_choose_the_rule():
    # a and b want a threshold above 0.4; c's own best threshold is different
    data = [_data("a", (1.0, 0.4)), _data("b", (1.0, 0.4)), _data("c", (0.2, 0.0))]
    res = kl.leave_one_out(data, kl.FAMILIES["threshold"])
    fold_c = res["folds"][2]
    assert fold_c["window"] == "c" and fold_c["config"]["threshold"] > 0.4
    assert fold_c["held_out"]["confirmed_tol1"]["tp"] == 0  # own best (<= 0.2) would give 1
    assert res["pooled"]["n_truth"] == 3


def test_ties_prefer_the_shipped_rule():
    assert kl.select([_data("a", (1.0, 0.0))], kl.FAMILIES["all"]) == kr.DEFAULT


def test_leave_one_out_needs_two_windows():
    with pytest.raises(ValueError, match="at least 2"):
        kl.leave_one_out([_data("a", (1.0, 0.0))], kl.FAMILIES["threshold"])


def test_extra_truth_is_scored_as_an_external_set(tmp_path):
    base = [_data("a", (1.0, 0.0)), _data("b", (1.0, 0.0))]
    rep = kl.report(base, extra=[_data("x", (0.2, 0.0))])
    ext = rep["families"]["threshold"]["external"]
    assert ext["n_truth"] == 1 and ext["windows"] == 1
    assert rep["families"]["threshold"]["pooled_with_extra"]["pooled"]["n_truth"] == 3


def test_load_windows_rejects_duplicate_ids_and_reads_extra_data_dir(tmp_path):
    extra = tmp_path / "t.json"
    extra.write_text(kt.DEFAULT_TRUTH.read_text(encoding="utf-8"), encoding="utf-8")
    with pytest.raises(ValueError, match="already in"):
        kl.load_extra(extra, {w.id for w in kt.load_truth()})
    raw = json.loads(extra.read_text(encoding="utf-8"))
    raw["windows"] = [dict(raw["windows"][1], id="new_window")]
    extra.write_text(json.dumps(raw), encoding="utf-8")
    (w,) = kl.load_extra(extra, {w.id for w in kt.load_truth()})
    for kind, suffix in (("key_audio", "audio"), ("key_hands", "hands")):
        src = ke.COMMITTED / kind / f"z_run_410_{suffix}.json"
        (tmp_path / f"new_window_{suffix}.json").write_bytes(src.read_bytes())
    d = kl.load_window(w, [tmp_path])
    assert len(d.events) > 0 and len(d.times) == len(d.cands) > 0


def test_committed_results_reproduce_from_committed_data():
    data = [kl.load_window(w) for w in kt.load_truth()]
    got = json.loads(json.dumps(kl.report(data)))
    assert got == json.loads(RESULTS.read_text(encoding="utf-8"))
    fixed = got["families"]["fixed"]
    c = fixed["pooled"]["confirmed_tol1"]
    assert (c["events"], c["tp"]) == (31, 27)  # no choice made: equals the in-sample row
