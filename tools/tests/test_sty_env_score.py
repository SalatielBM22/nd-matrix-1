import sty_env_score as s


def test_score_counts_each_reading():
    sty = bytearray(92)
    sty[79:82] = bytes([23, 40, 23])
    sty[85:88] = bytes([50, 60, 70])
    layer = {"entry": "a", "amp_knobs": [0, 127, 40]}
    got = s.score([layer, {"entry": "missing", "amp_knobs": [0, 0, 0]}], {"a": bytes(sty)})
    assert got == {
        "release = byte 79": (0, 1),
        "release = max of 79..81": (1, 1),
        "attack 0 while byte 88 is clear": (1, 1),
        "decay = one of 85..87, bytes not all 127": (0, 1),
    }
