import json

import audio_notes as an
import key_eval as ke
import key_truth as kt
import key_vision as kv


def test_locate_media_picks_file_with_audio_and_video(tmp_path, monkeypatch):
    (tmp_path / "a_vid123.mp4").write_bytes(b"x" * 10)  # video only
    (tmp_path / "b_vid123.mkv").write_bytes(b"x" * 5)  # video and audio
    streams = {"a_vid123.mp4": {"video"}, "b_vid123.mkv": {"video", "audio"}}
    monkeypatch.setattr(ke, "_streams", lambda p: streams[p.name])
    assert ke.locate_media("vid123", [tmp_path]).name == "b_vid123.mkv"
    try:
        ke.locate_media("missing", [tmp_path])
    except FileNotFoundError:
        pass
    else:
        raise AssertionError("expected FileNotFoundError")


def _ctx(tmp_path):
    w = kt.TruthWindow("w1", "vid", 10.0, 12.0, 40, 90, "ha88_overhead", (kt.TruthNote(60, 10.5),))
    media = tmp_path / ".reference" / "clip.mkv"
    media.parent.mkdir()
    media.write_bytes(b"")
    return ke.WindowContext(w, media)


def test_audio_events_come_from_the_json_cache(tmp_path):
    ctx = _ctx(tmp_path)
    cache = ctx.cache_path()
    assert cache.parent.name == ke.CACHE_NAME
    cache.parent.mkdir()
    cache.write_text(json.dumps([{"midi": 60, "onset_s": 10.5, "offset_s": 11.0, "strength": 3.0}]))
    (e,) = ctx.audio_events()
    assert e.midi == 60 and ctx.clip_start == 9.5 and ctx.clip_duration == 3.0


def test_support_uses_clip_relative_time(tmp_path):
    ctx = _ctx(tmp_path)
    ctx._events = [an.NoteEvent(60, 10.5, 10.9, 1.0)]
    cands = [set() for _ in range(12)]  # 12 frames at 4 fps: 3 s from the clip start 9.5
    cands[4] = {60}  # t = 10.5
    sup = ke._support(ctx, cands, 4.0, ctx.clip_start)
    assert 0 < sup[0] < 1
    rows = ke._as_event_dicts(ctx._events, sup, 0.1)
    assert rows[0]["confirmed"] is True and rows[0]["video_support"] == round(sup[0], 3)
    assert ke._as_event_dicts(ctx._events, [0.0], 0.3)[0]["confirmed"] is False


def test_variants_registered_and_geometry_choices():
    assert {
        "baseline",
        "baseline_geo",
        "onset30",
        "onset30_geo",
        "press30_geo",
        "baseline_auto",
        "onset30_auto",
    } <= set(ke.VARIANTS)
    assert kv.GEOMETRIES["ha88_overhead"].black_bottom != kv.BLACK_KEY_BOTTOM


def test_hands_row_rescores_from_the_committed_derived_data(monkeypatch):
    """No clip needed: audio events and fingertip landmarks are committed (docs/research/data)."""
    monkeypatch.setattr(
        ke, "locate_media", lambda *a, **k: (_ for _ in ()).throw(FileNotFoundError)
    )
    monkeypatch.setattr(
        ke.WindowContext, "cache_path", lambda self: ke.ROOT / "no-such-dir" / "x.json"
    )
    agg, per = ke.run_variant("hands30_geo", kt.load_truth())
    assert agg["n_truth"] == 58
    assert (agg["audio_tol1"]["events"], agg["audio_tol1"]["tp"]) == (46, 29)
    c = agg["confirmed_tol1"]
    assert (c["events"], c["tp"], c["precision"], c["recall"]) == (31, 27, 0.871, 0.466)
    assert all("events" in w for w in per)
