import key_gaplines as kg
import numpy as np
import pytest

H, W, WK, LEFT = 200, 640, 40.0, 10.0
ROWS = (100, 196)
MODEL = LEFT + WK * np.arange(16)


def _observed(x_model, y):
    """Lens-like tilt that grows with the distance from the centre: not affine across keys."""
    return x_model + 7.0 * ((x_model - W / 2) / (W / 2)) ** 3 * (y / H) + 1.0


def _image(occluded=()):
    ref = np.full((H, W), 200.0, dtype=np.float32)
    for y in range(ROWS[0], ROWS[1]):
        for j, m in enumerate(MODEL):
            x = _observed(m, y)
            for px in (int(np.floor(x)), int(np.floor(x)) + 1):
                if 0 <= px < W:
                    ref[y, px] = 40.0 + 160.0 * min(1.0, abs(px - x))
        for j in occluded:  # a finger over one gap in part of the rows
            if y < 130:
                x = int(_observed(MODEL[j], y))
                ref[y, x - 6 : x + 7] = 120.0
    return ref


def _rms(lines, x_of):
    errs = []
    for y in (110, 150, 190):
        for m in MODEL[1:-1]:
            errs.append(x_of(_observed(m, y) / W, y / H) * W - m)
    return float(np.sqrt(np.mean(np.square(errs))))


def test_per_boundary_lines_follow_tilt_that_one_affine_cannot():
    lines = kg.fit_gap_lines(_image(occluded=(5, 9)), ROWS, LEFT, WK)
    assert lines is not None and len(lines.model) >= 13
    got = _rms(lines, lambda x, y: kg.unwarp_lines(lines, x, y))
    assert got < 0.8
    # even the best affine at one height, fitted on the exact positions, is worse
    obs = np.array([_observed(m, 150) for m in MODEL[1:-1]])
    s, d = np.polyfit(obs, MODEL[1:-1], 1)
    affine = float(np.sqrt(np.mean((s * obs + d - MODEL[1:-1]) ** 2)))
    assert got < affine


def test_blank_image_gives_no_lines():
    assert kg.fit_gap_lines(np.full((H, W), 200.0), ROWS, LEFT, WK) is None


def test_points_outside_the_fitted_boundaries_shift_with_the_edge_line():
    lines = kg.GapLines(model=(0.25, 0.5), intercept=(0.26, 0.51), slope=(0.0, 0.0), top=0.5)
    assert kg.unwarp_lines(lines, 0.1, 0.8) == pytest.approx(0.09)
    assert kg.unwarp_lines(lines, 0.9, 0.8) == pytest.approx(0.89)
    assert kg.unwarp_lines(lines, 0.385, 0.8) == pytest.approx(0.375)
    assert kg.unwarp_lines(lines, 0.385, 0.2) == 0.385  # black-key zone unchanged
