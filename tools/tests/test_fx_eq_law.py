"""`tools/fx_eq_law.py`: capture parsing and the comparison, on synthetic words (no firmware)."""

import struct

import fx_eq_law as t


def word(x: float) -> int:
    return struct.unpack("<I", struct.pack("<f", x))[0]


def capture_file(tmp_path, rows):
    lines = ["unit,kind,mode,gain,freq,dm_word,word"]
    lines += [f"4,piano,{m},{g},{f},{a:#x},{word(v):#010x}" for m, g, f, a, v in rows]
    path = tmp_path / "cap.csv"
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


def test_capture_rows_are_keyed_by_setting_and_default_to_frequency_64(tmp_path):
    path = capture_file(tmp_path, [("mid", -30, "", 0xC19CD, 0.25), ("freq", 0, 5, 0xC19CD, 0.5)])
    assert t.read_capture(path) == {
        ("mid", -30, 64): {0xC19CD: 0.25},
        ("freq", 0, 5): {0xC19CD: 0.5},
    }


def test_the_knobs_of_a_setting_move_only_the_swept_ids():
    assert t.knobs(("bass", -3, 64)) == (-3, 0, 0, 64)
    assert t.knobs(("treble", 7, 64)) == (0, 0, 7, 64)
    assert t.knobs(("mid", 9, 64)) == (0, 9, 0, 64)
    assert t.knobs(("freq", 0, 12)) == (0, 0, 0, 12)
    assert t.knobs(("joint", -60, 127)) == (0, -60, 0, 127)


def test_an_install_printout_is_read_relative_to_its_base():
    text = f"pc 0x124d68 i1 0xb2040\n0xb2020 {word(0.5):#010x}\n"
    assert t.parse_install(text) == {-0x20: 0.5}


def test_the_mid_band_is_flat_without_mix_and_boosts_with_it():
    assert abs(t.mid_response_db(0.14, 0.67, 0.0, 1000.0)) < 1e-9
    assert t.mid_response_db(0.14, 0.67, 3.0, 975.0) > 10.0


def test_compare_reports_the_worst_word_and_the_joint_response():
    hw = {a: 0.0 for _, _, a in t.WORDS}
    hw.update({0xC19CD: 0.14, 0xC19D4: 3.0, 0xC19D5: 0.67})
    capture = {("joint", 60, 64): hw}
    exact = {offset: hw[address] for _, offset, address in t.WORDS}
    worst, response = t.compare(capture, lambda _: exact)
    assert response == 0.0 and set(worst.values()) == {0.0}
    off = {**exact, -0x18: 1.5}
    worst, response = t.compare(capture, lambda _: off)
    assert worst[("joint", "D")] == 0.5 and response > 3.0
