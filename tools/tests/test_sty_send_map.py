import sty_send_map as sm


def test_changed_words_reports_differences_and_missing_words():
    assert sm.changed_words({1: 5, 2: 6}, {1: 5, 2: 7, 3: 1}) == [(2, 6, 7), (3, -1, 1)]
    assert sm.changed_words({1: 5}, {1: 5}) == []


def test_csv_row_summarises_the_changed_range():
    words = [(0xB1000, 1, 2), (0xB1005, 1, 3)]
    assert sm.csv_row(0x128, 100, 0xC01BBE4C, words) == (
        "0x128,79,100,0xc01bbe4c,0xb1000,0xb1005,2,0x1,0x2"
    )
