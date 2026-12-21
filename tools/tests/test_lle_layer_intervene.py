import argparse

import lle_layer_intervene as i
import lle_level_patch as p


def test_edits_change_only_the_named_field_of_the_isolated_layer():
    data = p.with_levels(p.seal(bytes(48 + 820)), {"piano_a": 90, "piano_b": 78})
    args = argparse.Namespace(
        dyn_comp=[2], touch=[2], unison=[1], sound=["Piano/Grand/X Grand 1.npno"]
    )
    own, dyn, touch, unison, sound = i.edits(data, args)
    assert p.piano_field(unison[1], "piano_a", "unison") == 1
    assert p.piano_field(touch[1], "piano_a", "touch") == 2
    assert own[0] == "own" and p.level_of(own[1], "piano_a") == 127
    assert p.level_of(own[1], "piano_b") == 0
    assert p.piano_field(dyn[1], "piano_a", "dyn_comp") == 2
    assert p.piano_field(sound[1], "piano_a", "name_hash") != 0
    assert sound[2] == "Piano/Grand/X Grand 1.npno" and own[2] is None
