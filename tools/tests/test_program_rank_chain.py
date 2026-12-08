"""Tests of `program_rank_chain`: command line, result extraction, resume, program listing."""

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import program_rank_chain as pc  # noqa: E402


def ns() -> argparse.Namespace:
    p = Path("x")
    return argparse.Namespace(
        fw_dir=p, eeprom=p / "e", backup=p / "b", pno1=p / "p1", pno2=p / "p2", org2=p / "o2",
        sy=p / "sy", live=p / "live",
    )  # fmt: skip


def test_entry_name_of_a_program_file() -> None:
    assert pc.entry_of(Path("a/Program/Bank C/My Pad.ns4p")) == "Program/Bank C/My Pad.ns4p"


def test_live_command_has_default_chips_and_optional_return_path() -> None:
    cmd = pc.live_command(ns(), Path("Bank A/P.ns4p"), Path("o.json"), audio=False)
    chips = [cmd[i + 1] for i, a in enumerate(cmd) if a == "--chip"]
    assert [c.split("=")[0] for c in chips] == ["PNO:1", "PNO:2", "SY:0"]
    assert "--return-path" not in cmd and "--sy-timeline" in cmd
    assert pc.WINDOW in chips[1]
    assert pc.live_command(ns(), Path("P"), Path("o"), audio=True)[-1] == "--return-path"


def test_chips_follow_the_engines_of_scene_one() -> None:
    assert pc.chips_for(["organ"]) == ["PNO1"]
    assert pc.chips_for(["piano"]) == ["PNO1"]
    assert pc.chips_for(["none"]) == ["PNO1"]
    assert pc.chips_for(["synth"]) == ["PNO2"]
    assert pc.chips_for(["organ", "piano", "sample"]) == ["PNO1", "PNO2", "SY0"]
    cmd = pc.live_command(ns(), Path("P"), Path("o"), audio=False, chips=["PNO2"])
    assert "--sy-timeline" not in cmd and cmd.count("--chip") == 1


def test_piano_programs_run_the_smp_chip_only_when_its_image_is_given() -> None:
    assert pc.chips_for(["piano"], smp=True) == ["PNO1", "SMP0"]
    assert pc.chips_for(["organ"], smp=True) == ["PNO1"]
    assert pc.chips_for(["piano"]) == ["PNO1"]
    a = ns()
    a.smp = Path("smp.bin")
    cmd = pc.live_command(a, Path("P"), Path("o"), audio=False, chips=["PNO1", "SMP0"])
    chips = [cmd[i + 1] for i, x in enumerate(cmd) if x == "--chip"]
    assert chips[1] == "SMP:0=smp=smp.bin" and "--piano-bind" in cmd


def test_extract_keeps_the_smp_tap_numbers() -> None:
    r = run_result()
    assert pc.extract(r)["smp"] is None
    tap = {"kind": "audio", "peak_dbfs": -15.9, "fundamental_cycles": 0.006, "words": 9, "x": 1}
    r["smp_flash"] = {"tap": tap}
    assert pc.extract(r)["smp"] == {
        "kind": "audio", "peak_dbfs": -15.9, "fundamental_cycles": 0.006, "words": 9,
    }  # fmt: skip


def run_result() -> dict:
    chip = {
        "lane_peak": 0.5,
        "lane_rms": 0.1,
        "messages_sent": 7,
        "passes": 3,
        "halted": False,
        "errors": [],
    }
    return {
        "final": {"PNO1": chip, "PNO2": chip},
        "sy_timeline": {"prepare": 2, "go": 1, "peak": 0.04, "audio_ticks": 9, "junk": 1},
        "flagged_layers": [0, 2],
        "arm_messages": {"SY0p1": 290},
        "ticks": 2700,
    }


def test_extract_keeps_only_numbers_of_interest() -> None:
    e = pc.extract(run_result())
    assert set(e["chips"]) == {"PNO1", "PNO2"} and e["chips"]["PNO1"]["peak"] == 0.5
    assert e["sy"]["prepare"] == 2 and "junk" not in e["sy"]
    assert e["sy"]["voice0_playing_tick"] is None
    assert e["flagged_layers"] == 2 and e["ticks"] == 2700


def test_extract_without_sy_timeline() -> None:
    r = run_result()
    del r["sy_timeline"]
    assert pc.extract(r)["sy"]["prepare"] is None


def test_finished_reads_entries_for_resume(tmp_path: Path) -> None:
    f = tmp_path / "chain.jsonl"
    assert pc.finished(f) == set()
    rows = [{"entry": e, "census": {"chips": {}}} for e in ("a", "b")]
    f.write_text("".join(json.dumps(r) + "\n" for r in rows), "utf-8")
    assert pc.finished(f) == {"a", "b"}


def test_programs_listing_filters_and_orders(tmp_path: Path) -> None:
    for bank, name in [("Bank B", "z"), ("Bank A", "y"), ("Bank A", "x")]:
        d = tmp_path / bank
        d.mkdir(exist_ok=True)
        (d / f"{name}.ns4p").write_text("", "utf-8")
    names = [p.stem for p in pc.programs_of(tmp_path, None, 1, 10)]
    assert names == ["x", "y", "z"]
    assert [p.stem for p in pc.programs_of(tmp_path, "y", 1, 10)] == ["y"]
    assert [p.stem for p in pc.programs_of(tmp_path, None, 2, 10)] == ["x", "z"]
    assert len(pc.programs_of(tmp_path, None, 1, 2)) == 2


def test_arp_programs_are_held_longer_and_the_command_carries_it() -> None:
    assert pc.key_ticks_for({"arp": True}) == pc.ARP_KEY_TICKS == 15_000
    assert pc.key_ticks_for({"arp": False}) is None
    assert pc.key_ticks_for(None) is None
    cmd = pc.live_command(ns(), Path("P.ns4p"), Path("o.json"), False, ["PNO2"], 15_000)
    assert cmd[cmd.index("--key-ticks") + 1] == "15000"
    assert "--key-ticks" not in pc.live_command(ns(), Path("P.ns4p"), Path("o.json"), False)


def test_failed_entries_are_not_finished_and_are_dropped_for_the_retry(tmp_path: Path) -> None:
    f = tmp_path / "chain.jsonl"
    ok, bad = {"entry": "a", "census": {"chips": {}}}, {"entry": "b", "census": None}
    f.write_text("".join(json.dumps(r) + "\n" for r in (ok, bad)), "utf-8")
    assert pc.finished(f) == {"a"}
    assert pc.drop_failed(f) == 1
    assert [r["entry"] for r in pc.read_records(f)] == ["a"]
    assert pc.drop_failed(f) == 0 and pc.drop_failed(tmp_path / "none.jsonl") == 0


def test_audio_for_list_tolerates_crlf_and_blank_lines(tmp_path: Path) -> None:
    f = tmp_path / "audio.txt"
    f.write_bytes(b"Program/Bank A/X.ns4p\r\n\r\nProgram/Bank B/Y.ns4p\r\n")
    assert pc.audio_entries(f) == {"Program/Bank A/X.ns4p", "Program/Bank B/Y.ns4p"}


def test_extract_keeps_the_messages_of_the_key_phase() -> None:
    r = run_result()
    assert pc.extract(r)["key_arm_messages"] == {}
    r["phases"] = {"key": {"arm_messages": {"SMP0p1": 0, "PNO1p2": 4}}}
    assert pc.extract(r)["key_arm_messages"] == {"SMP0p1": 0, "PNO1p2": 4}


def test_missing_audio_run_of_an_audio_entry_is_retried(tmp_path: Path) -> None:
    f = tmp_path / "chain.jsonl"
    rows = [
        {"entry": "a", "census": {"chips": {}}, "audio": None},
        {"entry": "b", "census": {"chips": {}}, "audio": {"sy": {}}},
        {"entry": "c", "census": {"chips": {}}, "audio": None},
    ]
    f.write_text("".join(json.dumps(r) + chr(10) for r in rows), "utf-8")
    assert pc.finished(f, {"a", "b"}) == {"b", "c"}
    assert pc.drop_failed(f, {"a", "b"}) == 1
    assert [r["entry"] for r in pc.read_records(f)] == ["b", "c"]


def test_smp_run_gets_a_log_dir_for_the_tap_and_a_long_enough_hold() -> None:
    a = ns()
    a.smp = Path("smp.bin")
    cmd = pc.live_command(a, Path("P"), Path("o"), False, ["PNO1", "SMP0"], None, Path("lg"))
    assert cmd[cmd.index("--log") + 1] == "lg"
    assert cmd[cmd.index("--key-ticks") + 1] == str(pc.SMP_KEY_TICKS)
    arp = pc.live_command(a, Path("P"), Path("o"), False, ["SMP0"], pc.ARP_KEY_TICKS, Path("lg"))
    assert arp[arp.index("--key-ticks") + 1] == str(pc.ARP_KEY_TICKS)
    plain = pc.live_command(a, Path("P"), Path("o"), False, ["PNO1"], None, Path("lg"))
    assert "--log" not in plain and "--key-ticks" not in plain


def test_piano_layer_is_the_bound_one() -> None:
    lay = {
        "piano_a": {"gain": 1.0, "level": 0.5},
        "piano_b": {"gain": 1.0, "level": 0.5},
        "synth_a": {"gain": 1.0, "level": 1.0},
    }
    assert pc.piano_layers({"layers": lay}) == ["A"]  # the loader binds layer A
    lay["piano_a"]["gain"] = 0.0  # silent layer A is bound, B is not: no bus to read
    assert pc.piano_layers({"layers": lay}) == []
    del lay["piano_a"]  # only B enabled: B is the bound layer
    assert pc.piano_layers({"layers": lay}) == ["B"]
    lay["piano_b"]["level"] = 0.0
    assert pc.piano_layers({"layers": lay}) == []
    assert pc.piano_layers(None) == [] and pc.piano_layers({}) == []
    assert pc.BUS_KEY_TICKS > pc.SMP_KEY_TICKS


def test_resume_waits_for_the_requested_bus_levels(tmp_path: Path) -> None:
    ok = {"entry": "e1", "census": {"x": 1}, "bus": {"A": {"held_rms_db": -20.0}}}
    failed = {"entry": "e2", "census": {"x": 1}, "bus": {"A": None}}
    missing = {"entry": "e3", "census": {"x": 1}}
    plain = {"entry": "e4", "census": {"x": 1}}
    need = {"e1": ["A"], "e2": ["A"], "e3": ["A"], "e4": []}
    path = tmp_path / "chain.jsonl"
    path.write_text("".join(json.dumps(r) + chr(10) for r in (ok, failed, missing, plain)))
    assert pc.finished(path, set(), need) == {"e1", "e4"}
    assert pc.finished(path) == {"e1", "e2", "e3", "e4"}  # bus not requested: old rule
    assert pc.drop_failed(path, set(), need) == 2
    assert {r["entry"] for r in pc.read_records(path)} == {"e1", "e4"}


class Done:
    def __init__(self, code: int, write: bytes | None) -> None:
        self.returncode, self.write = code, write


def fake_run(code: int, write: bytes | None, seen: list):
    def run(cmd, **kw):  # noqa: ANN001, ARG001
        seen.append(cmd)
        if write is not None:
            log = Path(cmd[cmd.index("--log") + 1])
            log.mkdir(parents=True, exist_ok=True)
            (log / "smp_bus.f32").write_bytes(write)
        return Done(code, write)

    return run


def bus_bytes() -> bytes:
    import struct

    n = 13_000
    return b"".join(struct.pack("<ff", 0.1, 0.1) for _ in range(n))


def test_run_bus_returns_levels_or_none(monkeypatch) -> None:  # noqa: ANN001
    n = ns()
    n.smp = Path("smp")
    seen: list = []
    monkeypatch.setattr(pc.subprocess, "run", fake_run(0, bus_bytes(), seen))
    lv = pc.run_bus(n, Path("P"), ["PNO1", "SMP0"], "A")
    assert lv is not None and lv["held_rms_db"] is not None
    cmd = seen[0]
    assert cmd[cmd.index("--bus-tap") + 1] == hex(pc.smp_bus_levels.LAYER_BUS["A"])
    assert cmd[cmd.index("--key-ticks") + 1] == str(pc.BUS_KEY_TICKS)
    monkeypatch.setattr(pc.subprocess, "run", fake_run(1, bus_bytes(), []))
    assert pc.run_bus(n, Path("P"), ["PNO1", "SMP0"], "A") is None  # nonzero exit
    monkeypatch.setattr(pc.subprocess, "run", fake_run(0, None, []))
    assert pc.run_bus(n, Path("P"), ["PNO1", "SMP0"], "A") is None  # no bus file


def test_record_stores_bus_only_with_layers_and_the_smp_chip(monkeypatch) -> None:  # noqa: ANN001
    monkeypatch.setattr(pc, "run_live", lambda *a, **k: {"chips": {}})
    monkeypatch.setattr(pc, "run_bus", lambda ns_, p, chips, layer: {"layer": layer})
    prog = Path("Bank A/P.ns4p")
    with_bus = pc.record(ns(), prog, False, ["PNO1", "SMP0"], None, ["A"])
    assert with_bus["bus"] == {"A": {"layer": "A"}}
    assert "bus" not in pc.record(ns(), prog, False, ["PNO1", "SMP0"], None, None)
    assert "bus" not in pc.record(ns(), prog, False, ["PNO1"], None, ["A"])
    assert "bus" not in pc.record(ns(), prog, False, ["PNO1", "SMP0"], None, [])


def test_bus_tap_flags_only_with_the_smp_chip() -> None:
    n = ns()
    n.smp = Path("smp")
    with_smp = pc.live_command(
        n, Path("P"), Path("o"), False, ["PNO1", "SMP0"], None, Path("l"), 0x9405A
    )
    i = with_smp.index("--bus-tap")
    assert with_smp[i + 1] == "0x9405a" and "--bus-side" in with_smp
    without = pc.live_command(n, Path("P"), Path("o"), False, ["PNO1"], None, Path("l"), 0x9405A)
    assert "--bus-tap" not in without
