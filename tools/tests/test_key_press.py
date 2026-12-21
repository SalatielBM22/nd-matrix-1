import key_press as kp
import key_vision as kv
import numpy as np


def test_key_regions_split_black_top_and_white_front():
    geo = kv.GEOMETRIES["ha88_overhead"]
    keys = kv.build_keys_geo(geo)
    reg = kp.key_regions(keys, 216, 1920, geo.black_bottom, geo.panel_strip)
    black = reg[61]  # C#4
    white = reg[60]  # C4
    assert black[3] <= int(geo.black_bottom * 216)  # black region ends above the front
    assert white[2] >= int(geo.black_bottom * 216)  # white region starts below the black keys
    assert black[1] - black[0] < white[1] - white[0]


def test_key_features_ignore_skin_pixels():
    img = np.full((40, 40, 3), 200, dtype=np.uint8)
    skin = np.zeros((40, 40), dtype=bool)
    skin[:, :20] = True
    img[:, :20] = (255, 0, 0)
    regions = {60: (0, 40, 0, 40), 61: (0, 10, 0, 40)}
    lum, free = kp.key_features(img, regions, skin)
    assert abs(lum[0] - 200) < 0.5 and abs(free[0] - 0.5) < 1e-6
    assert np.isnan(lum[1]) and free[1] == 0.0  # fully covered key has no reading


def test_press_delta_sees_darkening_and_requires_visible_frames():
    t = np.arange(0, 1.0, 1 / 30)
    lum = np.where(t < 0.5, 200.0, 190.0).astype(np.float32)
    free = np.ones_like(lum)
    assert abs(kp.press_delta(t, lum, free, 0.5) + 10.0) < 1e-4
    assert kp.press_delta(t, lum, np.zeros_like(free), 0.5) is None  # key hidden
    assert kp.press_delta(t, lum, free, 5.0) is None  # no frames near the onset
