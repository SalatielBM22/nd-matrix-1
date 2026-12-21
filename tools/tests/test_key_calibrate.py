import key_calibrate as kc
import key_vision as kv
import numpy as np


def synthetic_keyboard(geo: kv.Geometry, width: int = 1920, height: int = 216) -> np.ndarray:
    """Grey luminance image: white keys with 2 px gaps, black keys on top (measured pattern)."""
    img = np.full((height, width), 235.0, dtype=np.float32)
    keys = kv.build_keys_geo(geo)
    bb = int(geo.black_bottom * height)
    for k in keys:
        x0 = int(round((k.x_center - k.x_half) * width))
        x1 = int(round((k.x_center + k.x_half) * width))
        if k.is_black:
            img[:bb, max(0, x0) : x1] = 20.0
        else:
            img[bb:, max(0, x0) : max(0, x0) + 2] = 120.0  # gap line at the key edge
    return img


def test_reference_luma_removes_a_moving_hand():
    frames = [np.full((20, 20, 3), 200, dtype=np.uint8) for _ in range(5)]
    for i, f in enumerate(frames[:2]):
        f[:, 5 * i : 5 * i + 5] = 0  # a dark blob in 2 of 5 frames
    ref = kc.reference_luma(frames)
    assert float(ref.min()) > 190


def test_calibrate_recovers_a_known_ha88_geometry():
    truth = kv.GEOMETRIES["ha88_overhead"]
    cal = kc.calibrate(synthetic_keyboard(truth), "ha88", truth.crop)
    assert cal is not None and cal.n_pairs == 7
    g = cal.geometry
    assert g.c_midi == 24
    assert abs(g.wk - truth.wk) * 1920 < 0.3
    assert abs(g.c_left - truth.c_left) * 1920 < 1.5
    assert abs(g.black_bottom - truth.black_bottom) < 0.03
    assert cal.rms_px < 1.5


def test_calibrate_compact_anchors_on_six_pairs():
    truth = kv.GEOMETRIES["compact73_overhead"]
    cal = kc.calibrate(synthetic_keyboard(truth, height=251), "compact73", truth.crop)
    assert cal is not None and cal.n_pairs == 6
    g = cal.geometry
    midis = {k.midi for k in kv.build_keys_geo(g) if 28 <= k.midi <= 100}
    assert midis == set(range(28, 101))


def test_calibrate_returns_none_for_non_keyboards_and_ambiguous_anchor():
    rng = np.random.default_rng(1)
    assert (
        kc.calibrate(rng.uniform(100, 140, (216, 1920)).astype(np.float32), "ha88", (0, 0, 1, 1))
        is None
    )
    truth = kv.GEOMETRIES["ha88_overhead"]
    img = synthetic_keyboard(truth)
    assert kc.calibrate(img, "compact73", truth.crop) is None  # 7 pairs do not fit the Compact


def test_anchor_midi_table():
    assert kc.anchor_midi("compact73", 6) == 37
    assert kc.anchor_midi("ha88", 7) == 25
    assert kc.anchor_midi("ha88", 5) is None


def test_clean_centers_drops_wide_runs_and_duplicates():
    assert kc.clean_centers([10, 11, 50, 90], [10, 10, 40, 10]) == [10, 90]
    assert kc.clean_centers([], []) == []


def test_calibrate_fits_tilted_gaps():
    truth = kv.GEOMETRIES["ha88_overhead"]
    img = synthetic_keyboard(truth)
    h, w = img.shape
    bb = int(truth.black_bottom * h)
    # redraw the front gaps tilted: the shift grows 8 px from the first to the last row
    img[bb:, :] = 235.0
    for k in kv.build_keys_geo(truth):
        if k.is_black:
            continue
        for y in range(bb, h):
            shift = 8.0 * (y - bb) / (h - bb)
            x0 = int(round((k.x_center - k.x_half) * w + shift))
            if 0 <= x0 < w - 1:
                img[y, x0 : x0 + 2] = 120.0
    cal = kc.calibrate(img, "ha88", truth.crop)
    assert cal is not None and cal.geometry.front_warp is not None
    ya, _sa, da, yb, _sb, db = cal.geometry.front_warp
    assert yb > ya and (db - da) * w > 1.5  # the lower band is shifted right of the upper one
    # unwarping the tilted gap of key 60 at the lower band lands near the table position
    k60 = next(k for k in kv.build_keys_geo(truth) if k.midi == 60)
    edge = k60.x_center - k60.x_half
    y = yb
    obs = edge + (8.0 * (y * h - bb) / (h - bb)) / w
    assert abs(kv.unwarp_x(cal.geometry, obs, y) - edge) * w < 2.0
