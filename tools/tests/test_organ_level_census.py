import csv
import struct

import numpy as np
import organ_level_census as o
import pytest


def wavf(x: np.ndarray, rate: int) -> bytes:
    pcm = np.repeat(x[:, None], 2, axis=1).astype("<f4").tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, rate, rate * 8, 8, 32)
    body = b"WAVEfmt " + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
    return b"RIFF" + struct.pack("<I", len(body)) + body


def tone(rate: int, on: float, amp: float, secs: float = 0.5) -> np.ndarray:
    t = np.arange(int(rate * secs)) / rate
    return np.where(t >= on, amp * np.sin(2 * np.pi * 200.0 * t), 0.0)


def test_held_rms_is_the_window_after_the_first_sound_at_any_rate():
    # A 0.2 amplitude sine has RMS 0.2 / sqrt(2) = -16.99 dBFS, wherever the key is.
    for rate, on in ((48000, 0.0), (43402, 0.0625)):
        got = o.held_rms_db(wavf(tone(rate, on, 0.2), rate))
        assert got == pytest.approx(-16.99, abs=0.1)


def test_held_rms_of_silence_is_none():
    assert o.held_rms_db(wavf(np.zeros(4800), 48000)) is None


def test_engine_of_reads_the_organ_layer_model_not_other_models():
    info = {"synth": {"filter_model": "Lp24"}, "organ": {"model": "Vox", "model_b": "B3"}}
    assert o.engine_of(info) == "Vox"
    assert o.engine_of({"piano": {}}) == "unknown"


def test_pno1_programs_keeps_only_the_pno_lane_taps(tmp_path):
    p = tmp_path / "c.csv"
    with p.open("w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["entry", "tap"])
        w.writerows([["a.ns4p", "pno1"], ["b.ns4p", "smp"], ["c.ns4p", "pno1"]])
    assert o.pno1_programs(p) == ["a.ns4p", "c.ns4p"]


def test_swell_boot_is_the_pedal_100_word_under_neutral():
    assert o.SWELL_BOOT_DB == pytest.approx(4.154, abs=0.001)


def test_add_deltas_is_native_minus_lle_host_and_swell_corrected():
    row = o.add_deltas(
        {
            "chain": -30.0,
            "chain_nofx": -31.0,
            "lane": -34.0,
            "def": -20.0,
            "host_dac": -40.0,
            "tone": None,
        }
    )
    assert row["chain_minus_dac"] == 10.0
    assert row["chain_nofx_minus_dac"] == 9.0
    assert row["chain_nofx_swell_minus_dac"] == pytest.approx(9.0 - o.SWELL_BOOT_DB)
    assert row["def_minus_dac"] == 20.0
    assert row["tone_minus_dac"] is None
    assert row["def_minus_chain"] == 10.0
    assert o.add_deltas({"chain_nofx": -31.0})["chain_nofx_swell_minus_dac"] is None


def test_summarize_groups_by_engine_and_skips_missing_values():
    rows = [
        {"engine": "B3", "chain_minus_dac": 4.0},
        {"engine": "B3", "chain_minus_dac": 6.0},
        {"engine": "Vox", "chain_minus_dac": None},
    ]
    s = o.summarize(rows)
    assert s["B3"]["programs"] == 2
    assert s["B3"]["chain_minus_dac"] == {"n": 2, "mean": 5.0, "median": 5.0, "sd": 1.0}
    assert s["Vox"]["chain_minus_dac"]["n"] == 0


def test_lle_env_plain_run_sets_nothing_and_the_install_run_sets_the_four_variables():
    assert o.lle_env(True) == {}
    env = o.lle_env(False)
    assert env["NS4_LLE_FX_INSTALL"] == "1000,25" and len(env) == 4


class _Fake:
    """Stands in for the subprocess layer of `measure`: records commands, writes LLE WAVs."""

    def __init__(self, monkeypatch, host: bool = True):
        self.cmds: list[tuple[list[str], dict | None]] = []
        self.host = host
        info = b'{"organ": {"model": "Vox", "model_b": "B3"}}'
        monkeypatch.setattr(o.subprocess, "run", lambda *a, **k: type("R", (), {"stdout": info})())
        monkeypatch.setattr(o, "_run", self.run)
        monkeypatch.setattr(o, "_native", lambda *a, **k: -30.0)

    def run(self, cmd, env=None, check=True):
        self.cmds.append((list(cmd), env))
        if cmd[0] == "lle":
            out = o.Path(cmd[cmd.index("--wav") + 1])
            out.mkdir(parents=True, exist_ok=True)
            (out / "x_pno1.wav").write_bytes(wavf(tone(48000, 0.0, 0.2), 48000))
            if self.host:
                (out / "x_fx1.wav").write_bytes(wavf(tone(48000, 0.0, 0.1), 48000))


def _args(tmp_path, **kw):
    ns = dict(
        ns4="ns4",
        lle="lle",
        lle_dir=tmp_path / "d",
        base_eeprom=tmp_path / "e",
        programs_root=tmp_path / "p",
        work=tmp_path / "w",
        plain_lle=False,
        ticks=o.LLE_TICKS,
        skip_lle=False,
    )
    ns.update(kw)
    return type("A", (), ns)()


def _lle_cmd(fake):
    return next(c for c in fake.cmds if c[0][0] == "lle")


def test_measure_passes_ticks_to_the_lle_run_and_the_install_env(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    o.measure("Program/A/x.ns4p", _args(tmp_path, ticks=15000))
    cmd, env = _lle_cmd(fake)
    assert cmd[cmd.index("--ticks") + 1] == "15000"
    assert env["NS4_LLE_FX_INSTALL"] == "1000,25"


def test_measure_clears_the_output_directory_before_the_lle_run(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    stale = tmp_path / "w" / "x" / "out" / "old_pno1.wav"
    stale.parent.mkdir(parents=True)
    stale.write_bytes(wavf(tone(48000, 0.0, 0.9), 48000))
    fake.host = False
    # the fake LLE run writes x_pno1.wav only: the stale file must be gone, not read
    o.measure("Program/A/x.ns4p", _args(tmp_path, plain_lle=True))
    assert not stale.exists()


def test_a_failed_lle_run_leaves_no_lane_instead_of_the_previous_one(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    stale = tmp_path / "w" / "x" / "out" / "old_pno1.wav"
    stale.parent.mkdir(parents=True)
    stale.write_bytes(wavf(tone(48000, 0.0, 0.9), 48000))
    monkeypatch.setattr(o, "_run", lambda cmd, env=None, check=True: None)
    row = o.measure("Program/A/x.ns4p", _args(tmp_path))
    assert row["lane"] is None and row["host_dac"] is None
    assert fake.cmds == []


def test_plain_run_uses_no_install_env_and_derives_the_host_from_the_lane(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch, host=False)
    row = o.measure("Program/A/x.ns4p", _args(tmp_path, plain_lle=True))
    _, env = _lle_cmd(fake)
    assert "NS4_LLE_FX_INSTALL" not in (env or {})
    assert row["host_from_lane"] is True
    assert row["host_dac"] == pytest.approx(row["lane"] + 20 * np.log10(0.3732), abs=1e-9)


def test_a_routed_host_wins_over_the_lane_derived_one(tmp_path, monkeypatch):
    _Fake(monkeypatch, host=True)
    row = o.measure("Program/A/x.ns4p", _args(tmp_path))
    assert "host_from_lane" not in row
    assert row["host_dac"] == pytest.approx(
        o.held_rms_db(wavf(tone(48000, 0.0, 0.1), 48000)) + o.DAC_OFFSET_DB
    )


def test_main_entry_replaces_the_census_list_and_forwards_ticks(tmp_path, monkeypatch):
    seen = []
    monkeypatch.setattr(
        o, "measure", lambda e, a: seen.append((e, a.ticks)) or {"entry": e, "engine": "Vox"}
    )
    csv_path = tmp_path / "c.csv"
    csv_path.write_text("entry,tap\nProgram/A/census.ns4p,pno1\n")
    base = [
        "--ns4",
        "n",
        "--lle",
        "l",
        "--lle-dir",
        "d",
        "--base-eeprom",
        "e",
        "--programs-root",
        "p",
        "--work",
        "w",
        "--census",
        str(csv_path),
    ]
    o.main([*base, "--entry", "Program/B/one.ns4p", "--entry", "Program/B/two.ns4p"])
    assert seen == [("Program/B/one.ns4p", 12000), ("Program/B/two.ns4p", 12000)]
    seen.clear()
    o.main([*base, "--ticks", "9000"])
    assert seen == [("Program/A/census.ns4p", 9000)]


def test_measure_note_and_velocity_reach_the_lle_run_and_a_separate_work_dir(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    row = o.measure("Program/A/x.ns4p", _args(tmp_path, note=72, velocity=64))
    cmd, _ = _lle_cmd(fake)
    assert cmd[cmd.index("--notes") + 1] == "72" and cmd[cmd.index("--velocity") + 1] == "64"
    assert (row["note"], row["velocity"]) == (72, 64)
    assert (tmp_path / "w" / "x_n72_v64" / "out").is_dir()


def test_default_note_and_velocity_keep_the_old_lle_command_and_work_dir(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    o.measure("Program/A/x.ns4p", _args(tmp_path))
    cmd, _ = _lle_cmd(fake)
    assert "--notes" not in cmd and "--velocity" not in cmd
    assert (tmp_path / "w" / "x" / "out").is_dir()


def test_native_render_uses_the_note_and_velocity_given(tmp_path, monkeypatch):
    seen = []
    monkeypatch.setattr(o, "_run", lambda cmd, env=None, check=True: seen.append(cmd))
    monkeypatch.setattr(o, "held_rms_db", lambda b: -1.0)
    out = tmp_path / "a.wav"
    out.write_bytes(b"")
    o._native(o.Path("ns4"), o.Path("p"), out, [], note=48, velocity=64)
    cmd = seen[0]
    assert cmd[cmd.index("--note") + 1] == "48" and cmd[cmd.index("--velocity") + 1] == "64"


def test_farfisa_processor_column_is_opt_in_and_swell_corrected(tmp_path, monkeypatch):
    fake = _Fake(monkeypatch)
    monkeypatch.setattr(
        o.subprocess,
        "run",
        lambda *a, **k: type(
            "R", (), {"stdout": b'{"organ": {"model": "Farfisa", "model_b": "B3"}}'}
        )(),
    )
    calls = []
    monkeypatch.setattr(
        o, "_native", lambda *a, **k: calls.append(a[3]) or (-35.0 if "on" in a[3] else -30.0)
    )
    row = o.measure("Program/A/x.ns4p", _args(tmp_path))
    assert "proc_nofx" not in row and fake.cmds
    row = o.measure("Program/A/x.ns4p", _args(tmp_path, farfisa_processor=True))
    assert ["--farfisa-processor", "on"] == calls[-1][-2:]
    want = row["proc_nofx"] - row["host_dac"] - o.SWELL_BOOT_DB
    assert row["proc_nofx_swell_minus_dac"] == pytest.approx(want)
    assert "proc_nofx_swell_minus_dac" in o.DELTA_COLUMNS


def test_processor_render_equal_to_the_default_bus_is_not_published(tmp_path, monkeypatch):
    _Fake(monkeypatch)
    monkeypatch.setattr(
        o.subprocess,
        "run",
        lambda *a, **k: type(
            "R", (), {"stdout": b'{"organ": {"model": "Farfisa", "model_b": "B3"}}'}
        )(),
    )
    monkeypatch.setattr(o, "_native", lambda *a, **k: -30.0)  # fallback: same as chain_nofx
    row = o.measure("Program/A/x.ns4p", _args(tmp_path, farfisa_processor=True))
    assert row["proc_nofx"] is None and row["proc_nofx_swell_minus_dac"] is None


@pytest.mark.parametrize(
    "flag, value", [("--note", "300"), ("--note", "-1"), ("--velocity", "0"), ("--velocity", "128")]
)
def test_out_of_range_note_and_velocity_are_a_usage_error_before_any_render(flag, value, tmp_path):
    base = ["--ns4", "n", "--lle", "l", "--lle-dir", "d", "--base-eeprom", "e"]
    base += ["--programs-root", "p", "--work", str(tmp_path), "--entry", "x.ns4p"]
    with pytest.raises(SystemExit) as e:
        o.main([*base, flag, value])
    assert e.value.code == 2


def test_the_edges_of_the_midi_ranges_are_accepted():
    assert (o._midi_note("0"), o._midi_note("127")) == (0, 127)
    assert (o._midi_velocity("1"), o._midi_velocity("127")) == (1, 127)
