import argparse
import struct

import lle_layer_intervene as i
import lle_level_patch as p
import numpy as np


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


def test_stereo_reports_channel_levels_and_phase(tmp_path):
    t = np.arange(4800) / 48_000.0
    left = 0.5 * np.sin(2 * np.pi * 100 * t)
    pcm = np.stack([left, -left], axis=1)
    body = (pcm * 32767).astype("<i2").tobytes()
    fmt = struct.pack("<HHIIHH", 1, 2, 48_000, 192_000, 4, 16)
    chunks = b"fmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(body)) + body
    path = tmp_path / "x.wav"
    path.write_bytes(b"RIFF" + struct.pack("<I", 4 + len(chunks)) + b"WAVE" + chunks)
    left_db, right_db, corr = i.stereo(path, 0.0, 0.1)
    assert abs(left_db - right_db) < 1e-6 and abs(left_db + 9.03) < 0.05
    assert corr < -0.999
