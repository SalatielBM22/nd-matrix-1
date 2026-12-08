"""Tests of `tools/sy_slot_census.py` (synthetic program dicts, no firmware)."""

import sy_slot_census as c


def prog(mask: int, modes: tuple[str, str, str], levels=(1.0, 1.0, 1.0)) -> dict:
    return {
        "global": {"scene_1_mask": mask},
        "synth": {
            f"layer_{n}": {"osc_mode": m, "level": lv}
            for n, m, lv in zip("abc", modes, levels, strict=True)
        },
    }


def test_only_enabled_sample_layers_with_a_level_count() -> None:
    p = prog(0b1100000, ("Analog", "Sample", "Sample"))  # A off: bits 5, 6 = B, C
    assert c.sample_layers(p) == [1, 2]
    assert c.sample_layers(prog(0b1100000, ("Sample", "Sample", "Sample"), (1, 0.0, 1))) == [2]
    assert c.sample_layers(prog(0b0010000, ("Sample", "Sample", "Sample"))) == [0]


def test_layer_to_frame_word_is_two_per_layer() -> None:
    assert [c.frame_word(i) for i in range(3)] == [0, 2, 4]


def test_classes_blind_partial_and_ok() -> None:
    rows = [
        {"entry": "A/blind", "samp": [1]},
        {"entry": "A/blind2", "samp": [1, 2]},
        {"entry": "A/partial", "samp": [0, 2]},
        {"entry": "A/ok", "samp": [0]},
        {"entry": "A/none", "samp": []},
    ]
    g = c.classify(rows)
    assert g["blind"] == ["A/blind", "A/blind2"]
    assert g["partial"] == ["A/partial"]
    assert g["ok"] == ["A/ok"]
