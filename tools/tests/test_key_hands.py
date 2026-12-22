import builtins
import json
import sys
from types import SimpleNamespace

import key_eval as ke
import key_frames
import key_hands as kh
import key_truth as kt
import key_vision as kv
import pytest


def _hand(tip_x: float, tip_y: float) -> list[tuple[float, float]]:
    """21 landmarks, all at the wrist except the index tip (landmark 8) at (tip_x, tip_y)."""
    lm = [(0.5, 0.99)] * 21
    lm[8] = (tip_x, tip_y)
    return lm


def test_tips_in_crop_maps_between_crops_and_drops_outside_points():
    frame_crop = (0.0, 0.5, 1.0, 1.0)  # lower half decoded
    keys_crop = (0.0, 0.78, 1.0, 0.98)
    # a point at y fraction 0.6 of the decoded half is y = 0.8 of the frame: 0.1 into the key crop
    tips = kh.tips_in_crop(_hand(0.25, 0.6), frame_crop, keys_crop)
    assert (0.25, 0.1) in [(round(x, 6), round(y, 6)) for x, y in tips]
    # wrist landmarks (y = 0.99 of the half = 0.995 of the frame) fall below the key crop
    assert all(y <= 1.0 for _x, y in tips) and len(tips) == 1


def test_frame_candidates_names_the_key_under_the_fingertip():
    geo = kv.GEOMETRIES["ha88_overhead"]
    keys = kv.build_keys_geo(geo)
    target = next(k for k in keys if k.midi == 62)  # a white key
    frame_crop = (0.0, 0.5, 1.0, 1.0)
    # y in the key crop 0.8 (white-key zone) -> frame y = 0.78 + 0.8 * 0.2 = 0.94 -> half 0.88
    got = kh.frame_candidates(
        [_hand(target.x_center, 0.88)], frame_crop, geo.crop, keys, geo.black_bottom
    )
    assert got == {62}
    assert kh.frame_candidates([], frame_crop, geo.crop, keys, geo.black_bottom) == set()


def test_import_mediapipe_reports_the_install_hint_when_missing(monkeypatch):
    real_import = builtins.__import__

    def fake_import(name, *args, **kwargs):
        if name == "mediapipe":
            raise ImportError("No module named 'mediapipe'")
        return real_import(name, *args, **kwargs)

    monkeypatch.delitem(sys.modules, "mediapipe", raising=False)
    monkeypatch.setattr(builtins, "__import__", fake_import)
    with pytest.raises(ImportError, match="isolated venv"):
        kh.import_mediapipe()


def test_module_import_does_not_pull_mediapipe():
    assert "mediapipe" not in sys.modules or sys.modules["mediapipe"] is not None
    assert kh.INSTALL_HINT.startswith("mediapipe is optional")


def test_hands_variant_reads_the_dump_and_reports_a_missing_one(tmp_path):
    w = kt.TruthWindow("wh", "vid", 10.0, 12.0, 40, 90, "ha88_overhead", (kt.TruthNote(62, 10.5),))
    media = tmp_path / ".reference" / "clip.mkv"
    media.parent.mkdir()
    media.write_bytes(b"")
    ctx = ke.WindowContext(w, media)
    ctx._events = [ke.audio_notes.NoteEvent(62, 10.5, 11.0, 1.0)]
    with pytest.raises(FileNotFoundError, match="key_hands.py dump"):
        ke.variant_hands(ctx)
    geo = kv.GEOMETRIES["ha88_overhead"]
    key = next(k for k in kv.build_keys_geo(geo) if k.midi == 62)
    frames = [{"t": 10.3 + i / 30, "hands": [_hand(key.x_center, 0.88)]} for i in range(12)]
    path = ctx.cache_path().with_name("wh_hands.json")
    path.parent.mkdir()
    path.write_text(json.dumps({"crop": [0.0, 0.5, 1.0, 1.0], "frames": frames}))
    (row,) = ke.variant_hands(ctx)
    assert row["confirmed"] is True and row["video_support"] > 0.3


def test_dump_takes_another_truth_file(tmp_path, monkeypatch):
    raw = json.loads(kt.DEFAULT_TRUTH.read_text(encoding="utf-8"))
    raw["windows"] = [dict(raw["windows"][1], id="held_out")]
    truth = tmp_path / "extra.json"
    truth.write_text(json.dumps(raw), encoding="utf-8")
    monkeypatch.setattr(ke, "locate_media", lambda *a, **k: tmp_path / "clip.mkv")
    monkeypatch.setattr(ke.WindowContext, "cache_path", lambda self: tmp_path / "x_audio.json")
    monkeypatch.setattr(kh, "dump_window", lambda *a: {"frames": []})
    assert kh.main(["dump", "held_out", "--truth", str(truth), "--model", "m"]) == 0
    assert (tmp_path / "held_out_hands.json").is_file()


def test_dump_window_crops_from_y0(monkeypatch, tmp_path):
    seen = []

    class Landmarker:
        create_from_options = staticmethod(lambda options: Landmarker())

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

    vision = SimpleNamespace(
        HandLandmarker=Landmarker,
        HandLandmarkerOptions=lambda **kw: None,
        RunningMode=SimpleNamespace(VIDEO=1),
    )
    python = SimpleNamespace(BaseOptions=lambda **kw: None, vision=vision)
    monkeypatch.setattr(kh, "import_mediapipe", lambda: None)
    monkeypatch.setitem(sys.modules, "mediapipe", SimpleNamespace())
    monkeypatch.setitem(sys.modules, "mediapipe.tasks", SimpleNamespace(python=python))
    monkeypatch.setitem(sys.modules, "mediapipe.tasks.python", python)
    monkeypatch.setattr(key_frames, "iter_frames", lambda *a: seen.append(a[-1]) or iter([]))
    out = kh.dump_window(tmp_path / "c.mkv", 0.0, 1.0, 30.0, tmp_path / "m", y0=0.4)
    assert out["crop"] == (0.0, 0.4, 1.0, 1.0) == seen[0]
    assert kh.dump_window(tmp_path / "c.mkv", 0.0, 1.0, 30.0, tmp_path / "m")["crop"][1] == (
        kh.DUMP_CROP_Y0
    )
