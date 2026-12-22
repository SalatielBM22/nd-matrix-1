"""`tools/fx_amp_pno.py`: golden parsing and the comparison helpers (no firmware)."""

import fx_amp_pno as t
import pytest


def test_golden_arrays_are_read_from_the_committed_files():
    text = (t.FX_DIR / "tests_amp_golden.rs").read_text()
    for name, _, _ in t.CASES:
        for suffix in ("FRAMES_IN", "FRAMES_OUT"):
            assert len(t.golden_array(text, f"{name}_{suffix}")) == 192
    chain = (t.FX_DIR / "tests_cabinet_golden.rs").read_text()
    assert len(t.golden_array(chain, "CHAIN_OUT")) == 1536
    taps = (t.FX_DIR / "fw_cabinet_taps.rs").read_text()
    assert [len(t.golden_array(taps, f"TAPS_{k}")) for k in (1, 3, 5)] == [400, 400, 400]


def test_a_missing_or_short_array_is_an_error():
    with pytest.raises(KeyError):
        t.golden_array("", "NOPE")
    with pytest.raises(ValueError):
        t.golden_array("pub const A: [u32; 2] = [0x1];", "A")


def test_differing_words_counts_and_refuses_unequal_lengths():
    assert t.differing_words([1, 2, 3], [1, 5, 3]) == 1
    with pytest.raises(ValueError):
        t.differing_words([1], [1, 2])


def test_parcels_are_short_words_from_a_pc():
    assert t.parcels(bytes([0, 0, 1, 0, 2, 0]), 1, 2) == [1, 2]


def test_the_organ_routines_are_as_long_as_the_fx_ones():
    for fx, pno in ((t.FX2_DRIVE, t.PNO_DRIVE), (t.FX2_CABINET, t.PNO_CABINET)):
        assert fx[1] - fx[0] == pno[1] - pno[0]
    assert t.PNO_DRIVE[0] + t.DRIVE_WORDS == t.PNO_CABINET[0]


def test_the_organ_pass_context_replaces_the_fx_one_only_for_the_call(monkeypatch):
    seen = []

    def fake(image, binary, rt, cases, dumps):
        seen.append(list(t.fo.PASS_ARGS))
        return ""

    before = list(t.fo.PASS_ARGS)
    monkeypatch.setattr(t.fo, "run_oracle", fake)
    t.oracle("img", None, None, [], set())
    assert seen == [list(t.PNO_PASS)]
    assert t.fo.PASS_ARGS == before
