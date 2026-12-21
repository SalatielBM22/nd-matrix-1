import json

import key_truth as kt


def _window(notes, lo=40, hi=90):
    return kt.TruthWindow("w", "vid", 10.0, 20.0, lo, hi, "ha88_overhead", tuple(notes))


def _ev(midi, onset, confirmed=True):
    return {"midi": midi, "onset_s": onset, "confirmed": confirmed}


def test_shipped_truth_file_loads_and_is_labelled():
    windows = kt.load_truth()
    assert len(windows) >= 3
    assert len({w.video for w in windows}) >= 2
    assert sum(len(w.notes) for w in windows) >= 55
    for w in windows:
        assert w.start_s < w.end_s and w.midi_lo < w.midi_hi
        assert all(w.midi_lo <= n.midi <= w.midi_hi for n in w.notes)
        assert all(w.start_s <= n.onset_s <= w.end_s for n in w.notes)
        assert [n.onset_s for n in w.notes] == sorted(n.onset_s for n in w.notes)


def test_load_truth_reads_custom_file(tmp_path):
    p = tmp_path / "t.json"
    p.write_text(
        json.dumps(
            {
                "windows": [
                    {
                        "id": "a", "video": "v", "start_s": 1, "end_s": 3, "midi_range": [50, 60],
                        "geometry": "ha88_overhead",
                        "notes": [{"midi": 55, "onset_s": 2.0}, {"midi": 52, "onset_s": 1.5}],
                    }
                ]
            }
        )
    )  # fmt: skip
    (w,) = kt.load_truth(p)
    assert [n.midi for n in w.notes] == [52, 55] and w.notes[0].confidence == "medium"
    assert w.clip(0.5) == (0.5, 3.0)
    assert w.clip(5.0)[0] == 0.0


def test_match_notes_is_one_to_one_and_respects_tolerance():
    truth = [kt.TruthNote(60, 1.0), kt.TruthNote(60, 1.1)]
    events = [_ev(60, 1.05), _ev(61, 1.12)]
    assert len(kt.match_notes(truth, events, 0)) == 1  # only the pitch-exact event matches
    assert len(kt.match_notes(truth, events, 1)) == 2
    assert kt.match_notes(truth, [_ev(60, 1.6)], 1) == []  # outside the onset tolerance


def test_score_window_filters_by_range_and_confirmation():
    w = _window([kt.TruthNote(60, 11.0), kt.TruthNote(64, 12.0)])
    events = [
        _ev(60, 11.05),
        _ev(65, 12.0, confirmed=False),
        _ev(30, 11.0),  # below the labelled range: ignored
        _ev(60, 25.0),  # after the window: ignored
    ]
    s = kt.score_window(w, events)
    assert s["audio_tol0"]["events"] == 2 and s["audio_tol0"]["tp"] == 1
    assert s["audio_tol1"]["tp"] == 2
    assert s["confirmed_tol1"]["events"] == 1 and s["confirmed_tol1"]["tp"] == 1
    assert abs(s["confirmed_tol0"]["onset_errs"][0] - 0.05) < 1e-9


def test_aggregate_and_report():
    w = _window([kt.TruthNote(60, 11.0), kt.TruthNote(64, 12.0)])
    s = kt.score_window(w, [_ev(60, 11.0), _ev(70, 13.0, confirmed=False), _ev(64, 12.0, False)])
    agg = kt.aggregate([s, s])
    assert agg["n_truth"] == 4
    assert agg["audio_tol0"]["precision"] == round(4 / 6, 3)
    assert agg["audio_tol0"]["recall"] == 1.0
    assert agg["confirmed_tol0"]["recall"] == 0.5
    assert agg["retention_tol0"] == 0.5  # one of two true audio events stays confirmed
    assert agg["rejection_tol0"] == 1.0  # both false audio events stay unconfirmed
    text = kt.format_report("x", agg)
    assert "2 windows, 4 truth notes" in text and "rejects" in text


def test_aggregate_handles_empty_sets():
    w = _window([])
    agg = kt.aggregate([kt.score_window(w, [])])
    assert agg["audio_tol0"]["precision"] is None and agg["confirmed_tol1"]["onset_mae_s"] is None


def test_wilson_interval_matches_known_values():
    lo, hi = kt.wilson_interval(27, 31)  # 0.871 precision of the MediaPipe row
    assert (lo, hi) == (0.711, 0.949)
    lo, hi = kt.wilson_interval(22, 32)
    assert (lo, hi) == (0.514, 0.82)
    assert kt.wilson_interval(0, 0) is None
    assert kt.wilson_interval(0, 5)[0] == 0.0 and kt.wilson_interval(5, 5)[1] == 1.0


def test_aggregate_reports_intervals():
    w = _window([kt.TruthNote(60, 11.0), kt.TruthNote(64, 12.0)])
    agg = kt.aggregate([kt.score_window(w, [_ev(60, 11.0)])])
    assert agg["confirmed_tol0"]["precision_ci95"] == kt.wilson_interval(1, 1)
    assert agg["confirmed_tol0"]["recall_ci95"] == kt.wilson_interval(1, 2)
