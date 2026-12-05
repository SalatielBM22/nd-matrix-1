"""Unit tests for tools/arm_organ_perc.py (pure helpers; the capture needs the firmware)."""

from __future__ import annotations

import arm_organ_perc as op


def test_setting_name_labels_the_four_edits() -> None:
    assert op.setting_name((1, 0, 1, 0)) == "E1H0S1L0"


def test_settings_start_with_everything_off_and_cover_each_edit() -> None:
    assert op.SETTINGS[0] == (0, 0, 0, 0)
    for i in range(4):
        assert any(s[i] == 1 for s in op.SETTINGS)


def test_perc_ids_are_the_four_b3_percussion_edits() -> None:
    assert list(op.PERC_IDS.values()) == [0x16B, 0x177, 0x178, 0x179]


def test_diff_words_reports_changed_and_new_words_only() -> None:
    base = [(1, 10), (2, 20)]
    other = [(1, 10), (2, 21), (3, 30)]
    assert sorted(op.diff_words(base, other)) == [(2, 21, 20), (3, 30, None)]
