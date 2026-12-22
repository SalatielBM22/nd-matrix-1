"""``key_ds_score``: matching, ignore boxes, intervals and miss causes."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import key_ds  # noqa: E402
import key_ds_score  # noqa: E402
import key_truth  # noqa: E402


def window(*notes: tuple[int, float], ignore: tuple[key_ds.Box, ...] = ()) -> key_ds.DsWindow:
    truth = key_truth.TruthWindow(
        "w",
        "vid",
        10.0,
        20.0,
        40,
        80,
        "ha88_overhead",
        tuple(key_truth.TruthNote(m, t) for m, t in notes),
    )
    return key_ds.DsWindow(truth, "dev", ignore, 0.0, 100.0, {}, (3840, 2160))


def ev(midi: int, onset_s: float, **extra) -> dict:
    return {"midi": midi, "onset_s": onset_s, **extra}


def test_scored_events_drop_unmatched_events_outside_window_range_or_in_ignore_box():
    w = window((60, 10.02), (62, 15.0), ignore=(key_ds.Box(17.0, 18.0, 40, 80),))
    events = [
        ev(60, 9.95),  # matched although it starts before the window
        ev(62, 15.05),
        ev(64, 9.95),  # outside, unmatched
        ev(64, 12.0),  # counted false positive
        ev(64, 17.5),  # ignore box
        ev(90, 12.0),  # above the pitch range
    ]
    kept, pairs = key_ds_score.scored_events(w, events, 0)
    assert [e["onset_s"] for e in kept] == [9.95, 15.05, 12.0]
    assert sorted(pairs) == [(0, 0), (1, 1)]


def test_score_window_counts_semitone_matches_only_with_tolerance():
    w = window((60, 12.0))
    assert key_ds_score.score_window(w, [ev(61, 12.08)], 0)["tp"] == 0
    row = key_ds_score.score_window(w, [ev(61, 12.08)], 1)
    assert (row["tp"], row["events"], row["truth"], row["onset_errs"]) == (1, 1, 1, [0.08])
    assert key_ds_score.score_window(w, [ev(60, 12.2)], 0)["tp"] == 0


def test_f1_interval_and_summary():
    rows = [
        {"tp": 8, "events": 10, "truth": 10, "onset_errs": [0.01, 0.03]},
        {"tp": 2, "events": 10, "truth": 10, "onset_errs": [-0.02]},
    ]
    lo, hi = key_ds_score.f1_interval(rows)
    assert lo == 0.2 and hi == 0.8
    out = key_ds_score.summarize(rows)
    assert (out["precision"], out["recall"], out["f1"]) == (0.5, 0.5, 0.5)
    assert out["precision_ci95"][0] < 0.5 < out["precision_ci95"][1]
    assert out["onset_median_s"] == 0.01
    assert key_ds_score.f1_interval([]) is None
    assert key_ds_score.f1(0, 0, 0) == 0.0
    empty = key_ds_score.summarize([{"tp": 0, "events": 0, "truth": 3, "onset_errs": []}])
    assert empty["precision"] is None and empty["onset_median_s"] is None


def test_attribute_misses_names_one_cause_per_note():
    w = window((60, 11.0), (62, 12.0), (64, 13.0), (65, 14.0))
    events = [
        ev(60, 11.0, confirmed=True),
        ev(62, 12.0, confirmed=False),  # the corrected geometry confirms it
        ev(64, 13.0, confirmed=False),  # rejected either way
    ]
    other = [ev(60, 11.0, confirmed=True), ev(62, 12.0, confirmed=True)]
    assert key_ds_score.attribute_misses(w, events, other, 0) == {
        "hit": 1,
        "audio_missed": 1,
        "video_rejected": 1,
        "geometry_wrong": 1,
    }
