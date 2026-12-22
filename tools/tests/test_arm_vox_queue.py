import arm_vox_queue as vq

DEFAULT = [0, 2, 5, 10]


def ticks_by_row(messages: list[tuple]) -> list[tuple]:
    return [(tick, row) for tick, row, _ in messages]


def test_default_drawbars_on_a_multiple_of_four_speak_in_slot_order():
    down, up = vq.predict(DEFAULT, 60)
    assert ticks_by_row(down) == [(3, 24), (17, 36), (17, 48), (47, 60)]
    assert ticks_by_row(up) == [(1, 60), (7, 48), (7, 36), (37, 24)]


def test_the_next_note_rotates_the_list():
    down, up = vq.predict(DEFAULT, 61)
    assert ticks_by_row(down) == [(3, 61), (17, 25), (17, 37), (47, 49)]
    assert ticks_by_row(up) == [(1, 49), (7, 37), (7, 25), (37, 61)]


def test_a_shared_row_adds_and_releases_in_slot_order():
    down, up = vq.predict([3, 4], 60)
    assert [m[1:] for m in down] == [(43, 8), (43, 24)]
    assert [m[1:] for m in up] == [(43, 16), (43, 0)]


def test_every_combination_is_listed_once():
    lists = vq.combos()
    assert len(lists) == 127
    assert len({tuple(s) for s in lists}) == 127
    assert max(len(s) for s in lists) == 13


def test_rows_fold_into_the_table():
    assert vq.row_of(21, 0) == 9
    assert vq.row_of(108, 19) == 84
