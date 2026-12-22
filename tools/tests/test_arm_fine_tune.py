import arm_fine_tune as ft


def test_offsets_truncate_toward_zero():
    assert ft.table_offset(50) == 64
    assert ft.table_offset(-50) == -64
    assert ft.table_offset(1) == 1
    assert ft.table_offset(-1) == -1
    assert ft.table_offset(3) == 3


def test_one_unit_is_one_cent_within_a_table_step():
    for v in range(-50, 51):
        assert abs(ft.table_offset(v) * ft.CENTS_PER_ENTRY - v) < ft.CENTS_PER_ENTRY


def test_usage_without_a_file():
    assert ft.main(["arm_fine_tune.py"]) == 2
