import audio_notes as an
import key_vision as kv
import numpy as np
import video_ref as vr


def test_build_keys_geometry():
    keys = kv.build_keys()
    assert len(keys) == 73
    assert sum(k.is_black for k in keys) == 30
    assert keys[0].midi == 28 and keys[-1].midi == 100
    assert [k.midi for k in keys] == sorted(k.midi for k in keys)
    whites = [k for k in keys if not k.is_black]
    assert len(whites) == kv.N_WHITE
    assert all(b.x_center > a.x_center for a, b in zip(whites, whites[1:], strict=False))


def synthetic_frame(x_frac: float, width_px: int = 60) -> np.ndarray:
    h, w = 251, 1920
    img = np.full((h, w, 3), 245, dtype=np.uint8)  # white keys
    cx = int(x_frac * w)
    # finger-shaped skin blob pointing up (top at y=80), wide enough to pass the width filter
    img[80:, cx - width_px // 2 : cx + width_px // 2] = (200, 140, 120)
    return img


def test_skin_mask_selects_skin_not_white_or_panel():
    img = synthetic_frame(0.5)
    img[:10, :] = (200, 20, 20)  # red panel strip
    m = kv.skin_mask(img)
    assert m[150, 960] and not m[150, 100] and not m[5, 960]


def test_candidate_keys_finds_key_under_finger():
    keys = kv.build_keys()
    target = next(k for k in keys if k.midi == 60)
    img = synthetic_frame(target.x_center)
    got = kv.candidate_keys(img, keys)
    assert any(abs(m - 60) <= 1 for m in got), got


WARM_WHITE_KEY = (228, 208, 183)  # median white-key front of OWQHkuJNDQ4 (research s10.9)


def test_mask_check_flags_a_warm_lit_keyboard():
    """With no hand in frame, warm-lit white keys pass the skin test and mark every key."""
    img = np.full((251, 1920, 3), WARM_WHITE_KEY, dtype=np.uint8)
    marked = kv.candidate_keys(img)
    assert len(marked) > 60, len(marked)
    check = kv.mask_check([marked] * 4)
    assert check == {"keys_marked_median": float(len(marked)), "over_marked": True}


def test_mask_check_accepts_ten_fingers():
    assert kv.mask_check([set(range(60, 70))] * 3)["over_marked"] is False
    assert kv.mask_check([set(range(60, 71))] * 3)["over_marked"] is True
    assert kv.mask_check([]) == {"keys_marked_median": 0.0, "over_marked": False}


def test_covered_keys_superset_of_finger_column():
    keys = kv.build_keys()
    target = next(k for k in keys if k.midi == 72)
    assert 72 in kv.covered_keys(synthetic_frame(target.x_center), keys)
    assert kv.covered_keys(np.full((251, 1920, 3), 245, dtype=np.uint8), keys) == set()


def test_video_support_fraction():
    ev = [an.NoteEvent(60, 0.0, 1.0, 1.0), an.NoteEvent(70, 0.0, 1.0, 1.0)]
    frames = [{60}] * 4 + [{61}] * 2  # 6 frames at 4 fps = 1.5 s
    sup = vr.video_support(ev, frames, fps=4.0, pad_s=0.0, tolerance=1)
    assert sup[0] == 1.0 and sup[1] == 0.0
    assert vr.video_support(ev, [], fps=4.0) == [0.0, 0.0]


def test_normalize_source_path(monkeypatch):
    monkeypatch.setattr(vr.sys, "platform", "win32")
    assert vr.normalize_source_path("/c/dev/x/y.webm") == "C:/dev/x/y.webm"
    assert vr.normalize_source_path("https://youtu.be/abc") == "https://youtu.be/abc"
    monkeypatch.setattr(vr.sys, "platform", "linux")
    assert vr.normalize_source_path("/c/dev/x") == "/c/dev/x"


def test_segment_stable_frames_splits_on_change_and_drops_blips():
    a = np.zeros((6, 8, 8), dtype=np.uint8)
    b = np.full((6, 8, 8), 200, dtype=np.uint8)
    blip = np.full((1, 8, 8), 255, dtype=np.uint8)
    stack = np.concatenate([a, blip, a, b])  # blip between identical segments is ignored
    segs = vr.segment_stable_frames(stack, step_s=1.0, min_len_s=2.0)
    assert segs == [(0.0, 13.0), (13.0, 19.0)]
    assert vr.segment_stable_frames(np.zeros((0, 4, 4)), 1.0) == []


def test_segment_stable_frames_detects_small_text_change_without_drift():
    base = np.zeros((10, 20, 40), dtype=np.uint8)
    drift = base.copy()
    for k in range(10):
        drift[k] += k  # slow global drift must not split
    assert vr.segment_stable_frames(drift, 1.0, min_len_s=2.0) == [(0.0, 10.0)]
    edit = np.concatenate([base[:5], base[5:].copy()])
    edit[5:, 5:15, 5:30] = 255  # ~ 12 % of pixels change (a text edit)
    assert vr.segment_stable_frames(edit, 1.0, min_len_s=2.0) == [(0.0, 5.0), (5.0, 10.0)]


def test_geometry_presets_cover_both_keyboards():
    compact = kv.build_keys_geo(kv.GEOMETRIES["compact73_overhead"])
    assert len(compact) == 73 and compact[0].midi == 28 and compact[-1].midi == 100
    legacy = {k.midi: k for k in kv.build_keys()}
    # the preset white keys sit on the legacy white keys. The legacy table labels every B one
    # semitone low (34 for 35): its step tuple is (1, 2, 2, 1, 2, 2, 2), the right one is
    # (1, 2, 2, 2, 1, 2, 2). Found while measuring the detector (see docs/research).
    for k in compact:
        if k.is_black:
            continue
        legacy_midi = k.midi - 1 if k.midi % 12 == 11 else k.midi
        assert abs(k.x_center - legacy[legacy_midi].x_center) < 1e-6, k.midi
    ha88 = kv.build_keys_geo(kv.GEOMETRIES["ha88_overhead"])
    by_midi = {k.midi: k for k in ha88}
    # C#1 = MIDI 25 at x = 52 px of 1920 and a 292 px octave (measured, see Geometry comment)
    assert abs(by_midi[25].x_center * 1920 - 52.0) < 1.5
    assert abs((by_midi[37].x_center - by_midi[25].x_center) * 1920 - 292.0) < 0.5
    assert (min(by_midi), max(by_midi)) == (23, 100)  # frame cut at both ends


def test_measured_black_offsets_differ_from_boundary_layout():
    geo = kv.GEOMETRIES["ha88_overhead"]
    keys = {k.midi: k for k in kv.build_keys_geo(geo)}
    d_white = keys[62].x_center  # D4
    c_sharp = keys[61].x_center
    assert c_sharp < d_white - 0.1 * geo.wk  # C# sits left of the C|D boundary + half white key


def test_front_affine_moves_white_keys_only():
    base = kv.GEOMETRIES["ha88_overhead"]
    from dataclasses import replace

    moved = replace(base, front_affine=(1.0, 0.01))
    a = {k.midi: k for k in kv.build_keys_geo(base)}
    b = {k.midi: k for k in kv.build_keys_geo(moved)}
    assert abs(b[60].x_center - a[60].x_center - 0.01) < 1e-9  # white
    assert b[61].x_center == a[61].x_center  # black keys stay on the top fit


def test_unwarp_x_follows_the_tilt_only_below_the_black_keys():
    from dataclasses import replace

    base = kv.GEOMETRIES["ha88_overhead"]
    geo = replace(base, front_warp=(0.6, 1.0, 0.0, 0.9, 1.0, 0.03))  # shift grows with y
    assert kv.unwarp_x(base, 0.5, 0.8) == 0.5  # no warp: identity
    assert kv.unwarp_x(geo, 0.5, 0.2) == 0.5  # black-key zone: unchanged
    assert abs(kv.unwarp_x(geo, 0.5, 0.6) - 0.5) < 1e-12  # top band: shift 0
    assert abs(kv.unwarp_x(geo, 0.53, 0.9) - 0.5) < 1e-12  # lower band: shift 0.03 removed
    assert abs(kv.unwarp_x(geo, 0.515, 0.75) - 0.5) < 1e-12  # halfway: shift 0.015
    assert abs(kv.unwarp_x(geo, 0.53, 1.0) - 0.5) < 1e-12  # clamped beyond the lower band
