"""``key_ds``: the committed DSoundman windows, their geometry and the derived-data store."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import key_ds  # noqa: E402
import key_eval  # noqa: E402
import key_hands  # noqa: E402
import key_vision  # noqa: E402


def test_committed_truth_set():
    windows = key_ds.load_windows()
    assert len(windows) == 9
    assert sum(len(w.truth.notes) for w in windows) == 330
    held = {w.video for w in windows if w.split == "heldout"}
    assert held == {"zhdWGoWux1w"}
    assert not held & {w.video for w in windows if w.split == "dev"}
    assert {w.sound for w in windows} == {"organ", "piano", "synth"}
    for w in windows:
        notes = w.truth.notes
        assert all(w.truth.start_s <= n.onset_s <= w.truth.end_s for n in notes), w.id
        assert all(w.truth.midi_lo <= n.midi <= w.truth.midi_hi for n in notes), w.id
        assert not any(b.holds(n.midi, n.onset_s) for b in w.ignore for n in notes), w.id
        assert len({(n.midi, n.onset_s) for n in notes}) == len(notes), w.id


def test_box_holds_its_edges():
    box = key_ds.Box(1.0, 2.0, 40, 50)
    assert box.holds(40, 1.0) and box.holds(50, 2.0)
    assert not box.holds(51, 1.5) and not box.holds(45, 2.1)


def test_geometry_places_the_keys_where_the_labels_measured_them():
    w = key_ds.load_windows()[0]
    keys = {k.midi: k for k in key_vision.build_keys_geo(w.geometry)}
    width, height = w.frame
    # the C of MIDI m starts at x_c_m1 + 7 * (m // 12) white keys
    assert abs((keys[60].x_center - keys[60].x_half) * width - (w.x_c_m1 + 35 * w.wk)) < 1.0
    assert w.geometry.crop[1] == w.rows["top"] / height
    assert w.geometry.crop[3] == w.rows["front"] / height
    assert 0.6 < w.geometry.black_bottom < 0.7
    assert w.video in w.truth.video and w.id == w.truth.id


def test_read_write_round_trip(tmp_path):
    path = key_ds.write("w", "edge", [{"midi": 60}], tmp_path)
    assert path.name == "w_edge.json"
    assert key_ds.read("w", "edge", tmp_path) == [{"midi": 60}]


def test_dump_crops_above_the_keys_and_stores_the_landmarks(tmp_path, monkeypatch):
    media = tmp_path / ".reference" / "clips" / "clip.mkv"
    calls = []

    def fake_dump(*args, **kwargs):
        calls.append((args, kwargs))
        return {"frames": [], "crop": [0.0, kwargs["y0"], 1.0, 1.0]}

    monkeypatch.setattr(key_eval, "locate_media", lambda video: media)
    monkeypatch.setattr(key_hands, "dump_window", fake_dump)
    w = key_ds.load_windows()[0]
    key_ds.dump([w], store=tmp_path)
    (args, kwargs) = calls[0]
    assert args[4] == tmp_path / ".reference" / "mediapipe-trial" / key_hands.MODEL_NAME
    assert kwargs["y0"] == round(w.rows["top"] / w.frame[1] - key_ds.DUMP_MARGIN, 3)
    assert json.loads((tmp_path / f"{w.id}_hands.json").read_text())["frames"] == []


def test_main_dumps_only_the_named_windows(monkeypatch):
    seen = []
    monkeypatch.setattr(key_ds, "dump", lambda windows: seen.extend(w.id for w in windows))
    assert key_ds.main(["dump", "v04_b"]) == 0
    assert seen == ["v04_b"]
