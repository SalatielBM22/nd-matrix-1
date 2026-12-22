"""The committed ARM capture: the organ unit's Amp EQ words equal the piano unit's."""

import csv
from pathlib import Path

import organ_amp_copies

FITS = Path(__file__).resolve().parents[2] / "docs" / "research" / "data" / "fx-param-fits.csv"
EQ_IDS = {f"Edt_Effects_kAmp{n}" for n in ("Treble", "Bass", "Mid", "MidFreq")}
# Offset of the organ unit's word from the piano unit's, per module list.
SHIFT = {"0xc04438d8": 18, "0xc044398c": 2}


def test_organ_words_match_piano_words_at_a_constant_offset():
    assert "tone stack, 2 frames" in organ_amp_copies.ROUTINES
    organ, piano = {}, {}
    with FITS.open(newline="") as f:
        for row in csv.DictReader(f):
            if row["id"] not in EQ_IDS:
                continue
            kinds = row["kinds"].split("+")
            samples = dict(x.split(":") for x in row["samples"].split(";"))
            ctx = int(row["ctx"])
            if "organ" in kinds:
                organ[(row["id"], row["type"], ctx)] = samples
            if "piano" in kinds:
                piano[(row["id"], row["type"], ctx + SHIFT[row["list"]])] = samples
    assert len(organ) == 120 and set(organ) == set(piano)
    assert all(set(organ[k]) == set(piano[k]) for k in organ)
    assert sum(map(len, organ.values())) == 1408
    differ = [(k, v) for k in organ for v in organ[k] if organ[k][v] != piano[k][v]]
    # One capture artefact out of 1,408 words: the integer 1 in place of the float.
    assert differ == [(("Edt_Effects_kAmpBass", "9", -2), "-58")]
    assert organ[differ[0][0]]["-58"] == "0x00000001"
