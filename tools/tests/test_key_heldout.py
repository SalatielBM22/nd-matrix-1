"""The held-out truth set stays separate from the in-sample one and rescores from derived data."""

import json
from pathlib import Path

import key_eval as ke
import key_truth as kt
import pytest

DATA = Path(__file__).resolve().parents[2] / "docs" / "research" / "data"
HELDOUT = DATA / "key_truth_heldout.json"


def test_heldout_windows_do_not_overlap_the_in_sample_windows():
    held, used = kt.load_truth(HELDOUT), kt.load_truth()
    assert sum(len(w.notes) for w in held) == 61
    assert not {w.id for w in held} & {w.id for w in used}
    for a in held:
        lo, length = a.clip()
        for b in used:
            if a.video == b.video:
                start, dur = b.clip()
                assert lo + length <= start or start + dur <= lo, (a.id, b.id)
        for n in a.notes:
            assert a.start_s <= n.onset_s <= a.end_s, (a.id, n)
            assert a.midi_lo <= n.midi <= a.midi_hi, (a.id, n)


@pytest.mark.parametrize("variant", ["hands30_geo"])
def test_heldout_row_rescores_from_the_committed_derived_data(variant):
    agg, _ = ke.run_variant(variant, kt.load_truth(HELDOUT))
    want = json.loads((DATA / "key_eval_heldout_results.json").read_text(encoding="utf-8"))
    for tol in (0, 1):
        got, exp = agg[f"confirmed_tol{tol}"], want[variant]["held_out"][f"confirmed_tol{tol}"]
        assert (got["tp"], got["events"]) == (exp["tp"], exp["events"])
