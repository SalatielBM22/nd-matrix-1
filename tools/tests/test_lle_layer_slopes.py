import argparse
import threading
from concurrent.futures import ThreadPoolExecutor

import lle_layer_slopes as s
import lle_level_patch as p
import pytest


def program() -> bytes:
    return p.with_levels(p.seal(bytes(48 + 820)), {"piano_a": 100, "piano_b": 78, "synth_a": 50})


def test_variants_isolate_the_layer_and_keep_the_stored_program():
    v = s.variants(program(), "piano_a")
    assert set(v) == {"stored", "L127", "L90", "L64", "L40", "V40", "V70", "V127", "fxoff"}
    assert v["stored"] == (program(), 100)
    data, vel = v["L64"]
    assert vel == 100 and p.level_of(data, "piano_a") == 64
    assert p.level_of(data, "piano_b") == 0 and p.level_of(data, "synth_a") == 0
    assert v["V40"][1] == 40 and p.level_of(v["V40"][0], "piano_a") == 127


def test_the_active_layer():
    assert s.active_layer(program(), "smp-key", False) == "piano_a"
    assert s.active_layer(program(), "sy-key", True) == "synth_a"


def test_a_piano_b_only_program_is_rejected():
    # smp-key binds the sound to layer A and taps layer A, so a B sweep would measure another layer
    with pytest.raises(RuntimeError, match="piano B"):
        s.active_layer(program(), "smp-key", True)


def test_scenarios_follow_the_cause_primary(tmp_path):
    csv = tmp_path / "c.csv"
    csv.write_text("entry,primary\na,piano\nb,scenario\nc,synth\n")
    assert s.scenarios(csv, "piano,scenario") == {"a": "smp-key", "b": "sy-key"}
    assert s.scenarios(csv, "scenario") == {"b": "sy-key"}


def test_the_stand_in_sample_id_is_the_name_hash_of_its_stem():
    assert s.standin_sample_id() != 0


def test_program_fields_follow_the_piano_layer():
    data = p.with_piano_field(p.seal(bytes(48 + 820)), "piano_b", "dyn_comp", 2)
    got = s.program_fields(data, "piano_b", "Piano/Grand/X 1.npno")
    assert got == {"piano_file": "X 1", "dyn_comp": 2, "unison": 0, "touch": 0}
    assert s.program_fields(data, "synth_a", None) == {}
    log = 'piano_a: Some("A.npno"), piano_b: Some("B.npno")'
    assert s.layer_member(log, "piano_b") == "B.npno"


def test_the_peek_line_gives_the_low_byte():
    log = "arm-peek 0xC055D720>0x5B8:1 = 0x90c90318: 00000101\n"
    assert s.parse_peek(log) == 1
    with pytest.raises(RuntimeError):
        s.parse_peek("nothing")


def test_two_workers_caching_the_same_piano_both_get_it(tmp_path, monkeypatch):
    both = threading.Barrier(2)

    def extract(args, member, out):
        out.write_bytes(b"npno")
        both.wait(timeout=10)

    monkeypatch.setattr(s, "extract", extract)
    args = argparse.Namespace(work=tmp_path)
    with ThreadPoolExecutor(2) as ex:
        got = list(ex.map(lambda _: s.piano_file(args, "Piano/Grand/X 1.npno"), range(2)))
    assert [p_.read_bytes() for p_ in got] == [b"npno", b"npno"]
    assert [f.name for f in (tmp_path / "npno").iterdir()] == ["X 1.npno"]


def test_the_sample_must_be_the_stand_in_the_native_render_names(tmp_path, monkeypatch):
    def extract(args, member, out):
        assert member == s.census.STAND_IN_SAMPLE
        out.write_bytes(b"accordion")

    monkeypatch.setattr(s, "extract", extract)
    sample = tmp_path / "sample.nsmp4"
    args = argparse.Namespace(work=tmp_path, sample=sample)
    sample.write_bytes(b"accordion")
    s.check_standin(args)
    sample.write_bytes(b"flute")
    with pytest.raises(RuntimeError, match="stand-in"):
        s.check_standin(args)


def test_a_saved_piano_b_record_is_removed_not_reused(tmp_path):
    saved = tmp_path / f"{s.census.slug('Program/x.ns4p')}.json"
    saved.write_text('{"layer": "piano_b"}')
    with pytest.raises(RuntimeError, match="piano B"):
        s.measure(argparse.Namespace(work=tmp_path), "Program/x.ns4p", "smp-key", 0)
    assert not saved.exists()
