import csv
from pathlib import Path

import arm_arp_accent as acc

DATA = Path(__file__).resolve().parents[2] / "docs/research/data/arp-accent.csv"


def test_accent_adds_0x38_to_g_and_saturates():
    assert acc.expected_g(41, True) == 97
    assert acc.expected_g(98, True) == 127
    assert acc.expected_g(41, False) == 41


def test_key_words_give_g_and_releases_are_skipped():
    assert acc.key_g(0x0000_A900) == 41
    assert acc.key_g(0x200C_E100) == 97
    assert acc.key_g(0x4000_A921) is None
    assert acc.key_g(0x0000_2900) is None


def test_rows_join_the_key_words_to_the_event_before_them():
    log = [
        ("msg", 0xC1DCC, 0x0000_A900),  # before any event: ignored
        ("on", 0, 1),
        ("on", 0, 1),
        ("msg", 0xC1DCC, 0x0000_E100),
        ("msg", 0xB2F26, 0x0002_6000),
        ("on", 1, 0),
        ("msg", 0xC1DCE, 0x0000_A900),
        ("off", 0, 0),
        ("msg", 0xC1DCE, 0x0300_E100),  # the release of that note: ignored
    ]
    assert acc.rows(70, log) == [(70, 0, 1, "97"), (70, 1, 0, "41")]


def test_the_firmware_rows_follow_the_law_except_the_first_note():
    with DATA.open(encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    plain = {r["velocity"]: int(r["g"]) for r in rows if r["accent"] == "0"}
    accented = [r for r in rows if r["accent"] == "1"]
    assert {r["velocity"] for r in accented} == {"20", "70", "100", "127"}
    for r in accented:
        want = acc.expected_g(plain[r["velocity"]], r["event"] != "0")
        assert int(r["g"]) == want, r
