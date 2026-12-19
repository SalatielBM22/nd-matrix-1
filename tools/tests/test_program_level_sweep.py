import program_level_sweep as s
import pytest


def doc():
    return {
        "global": {"section_enable_i": 7},
        "organ": {"layer_a_level": 0.3, "layer_b_level": 0.7},
        "piano": {"layer_a": {"level": 1.0}, "layer_b": {"level": 0.4}},
        "synth": {"layer_a": {"level": 0.5}, "layer_b": {"level": 0.2}, "layer_c": {"level": 0.3}},
    }


def test_edited_applies_levels_and_sections_without_touching_the_original():
    d = doc()
    out = s.edited(d, s.HOST_LEVELS, 4)
    assert out["organ"]["layer_a_level"] == pytest.approx(0.64)
    assert out["piano"]["layer_a"]["level"] == pytest.approx(0.68)
    assert out["piano"]["layer_b"]["level"] == 0.0
    assert out["global"]["section_enable_i"] == 4
    assert d["organ"]["layer_a_level"] == 0.3 and d["global"]["section_enable_i"] == 7


def test_edited_keeps_sections_when_none():
    assert s.edited(doc(), None, None)["global"]["section_enable_i"] == 7


def test_set_path_rejects_unknown_key():
    with pytest.raises(KeyError):
        s.set_path(doc(), "organ.nope", 1)


def test_balance():
    assert s.balance(-30.0, -20.0) == -10.0
    assert s.balance(None, -20.0) is None
