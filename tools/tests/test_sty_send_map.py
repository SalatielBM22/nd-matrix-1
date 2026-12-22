import sty_send_map as sm


def test_changed_words_keeps_each_destination_apart():
    a, b = ("PNO", 2, 1), ("ORG", 2, 1)
    assert sm.changed_words({a: 5, b: 5}, {a: 5, b: 7}) == [(b, 5, 7)]
    assert sm.changed_words({}, {a: 1}) == [(a, -1, 1)]


def test_csv_rows_summarise_one_line_per_chip_and_core():
    words = [(("ORG", 1, 0xB1000), 1, 2), (("PNO", 2, 0xB1000), 1, 2), (("PNO", 2, 0xB1005), 1, 3)]
    assert sm.csv_rows(0x128, 100, 0xC01BBE4C, words) == [
        "0x128,79,100,0xc01bbe4c,ORG,1,0xb1000,0xb1000,1,0x1,0x2",
        "0x128,79,100,0xc01bbe4c,PNO,2,0xb1000,0xb1005,2,0x1,0x2",
    ]
