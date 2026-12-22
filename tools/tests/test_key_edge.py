"""``key_edge``: synthetic key-back rows with known presses."""

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import key_edge  # noqa: E402
import key_vision  # noqa: E402

WIDTH = 700
# two octaves C4..B5 across the whole width: a white key is 50 px
GEO = key_vision.Geometry("t", (0.0, 0.0, 1.0, 1.0), 60, 0.0, 1 / 14, 60, 83)


def clip(frames: int = 60) -> tuple[list[float], np.ndarray, np.ndarray]:
    rng = np.random.default_rng(1)
    rows = 200.0 + rng.normal(0.0, 0.3, (frames, WIDTH))
    return [round(10 + i / 30, 3) for i in range(frames)], rows, np.zeros((frames, WIDTH))


def test_key_regions_cut_the_black_keys_out_of_white_keys():
    regions = key_edge.key_regions(GEO, WIDTH)
    c, c_sharp, d = regions[60], regions[61], regions[62]
    assert c_sharp.is_black and not c.is_black
    assert c.x1 <= c_sharp.x0 and c_sharp.x1 <= d.x0


def test_white_press_is_proposed_once_with_its_onset():
    times, rows, skin = clip()
    r = key_edge.key_regions(GEO, WIDTH)[64]
    rows[20:34, r.x0 : r.x1] -= 30
    found = key_edge.propose(times, rows, skin, GEO)
    assert [(e["midi"], e["onset_s"]) for e in found] == [(64, times[20])]
    assert found[0]["offset_s"] == times[33]
    assert found[0]["black"] == 0 and found[0]["level"] > 20


def test_black_press_shows_as_a_brighter_neighbour():
    times, rows, skin = clip()
    r = key_edge.key_regions(GEO, WIDTH)[62]
    rows[25:40, r.x0 : r.x1] += 20
    found = key_edge.propose(times, rows, skin, GEO)
    assert {(e["midi"], e["onset_s"]) for e in found if e["black"]} == {
        (61, times[25]),
        (63, times[25]),
    }
    # known false positive: the end of the brightening reads as a press of the white neighbour
    assert [(e["midi"], e["onset_s"]) for e in found if not e["black"]] == [(62, times[40])]


def test_a_long_press_adds_a_false_black_key_at_its_release():
    # known limit: 40 of 60 frames pressed, so the black-key rest level is the pressed level
    times, rows, skin = clip()
    r = key_edge.key_regions(GEO, WIDTH)[64]
    rows[10:50, r.x0 : r.x1] -= 30
    found = {(e["midi"], e["onset_s"]) for e in key_edge.propose(times, rows, skin, GEO)}
    assert {(64, times[10]), (63, times[50])} <= found


def test_a_single_frame_and_a_whole_frame_flash_are_not_presses():
    times, rows, skin = clip()
    r = key_edge.key_regions(GEO, WIDTH)[64]
    rows[20, r.x0 : r.x1] -= 30
    rows[40:] *= 1.15
    assert key_edge.propose(times, rows, skin, GEO) == []


def test_common_mode_is_removed_with_the_sign_of_each_signal():
    # the frame brightens: white signals (darkening) step down, black signals (brightening) up
    regions = key_edge.key_regions(GEO, WIDTH)
    flash = np.array([0.0, 5.0, 0.0])
    steps = {m: flash.copy() if r.is_black else -flash for m, r in regions.items()}
    out = key_edge.remove_common_mode(steps, regions)
    assert all(np.allclose(s, 0.0) for s in out.values())


def test_skin_above_the_usual_share_is_reported():
    times, rows, skin = clip()
    r = key_edge.key_regions(GEO, WIDTH)[64]
    skin[:, r.x0 : r.x1] = 0.6  # a cream key matches the skin mask all the time
    rows[20:40, r.x0 : r.x1] -= 30
    assert key_edge.propose(times, rows, skin, GEO)[0]["skin"] == 0.0


def test_rise_threshold_onsets_and_hold():
    s = np.array([0.0, 0, 0, 0, 10, 10, 10, 0, 0])
    step = key_edge.rise(s)
    assert key_edge.onsets(s, step, 4.0) == [4]
    assert key_edge.held_until(s, 4, 5.0) == 6
    assert key_edge.threshold(np.zeros(5), False) == key_edge.WHITE_THRESHOLD
    assert key_edge.threshold(np.full(5, 10.0), True) > key_edge.BLACK_THRESHOLD


def test_read_band_averages_rows(monkeypatch):
    frame = np.full((4, 6, 3), 100, dtype=np.uint8)
    monkeypatch.setattr(
        key_edge.key_frames, "iter_frames", lambda *a: iter([(1.0, frame), (1.1, frame)])
    )
    times, rows, skin = key_edge.read_band(Path("x"), 1.0, 0.2, (0.5, 0.52))
    assert times == [1.0, 1.1]
    assert rows.shape == (2, 6) and np.allclose(rows, 100, atol=0.5)
    assert skin.shape == (2, 6) and not skin.any()
