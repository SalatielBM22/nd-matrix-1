from pathlib import Path

import lle_sensitivity as s
import pytest

ROOT = Path(__file__).resolve().parents[2]


@pytest.mark.parametrize("m", s.MUTATIONS, ids=lambda m: m.name)
def test_every_mutation_matches_the_tree_exactly_once(m):
    assert (ROOT / m.file).read_text(encoding="utf-8").count(m.old) == 1
    assert m.old != m.new


def test_names_are_unique():
    names = [m.name for m in s.MUTATIONS]
    assert len(names) == len(set(names))


def test_applied_restores_the_file_also_on_error(tmp_path):
    (tmp_path / "f.rs").write_text("A = 1;\n", encoding="utf-8")
    m = s.Mutation("m", "f.rs", "A = 1;", "A = 2;")
    with pytest.raises(RuntimeError), s.applied(tmp_path, m):
        assert (tmp_path / "f.rs").read_text(encoding="utf-8") == "A = 2;\n"
        raise RuntimeError
    assert (tmp_path / "f.rs").read_text(encoding="utf-8") == "A = 1;\n"
    with pytest.raises(ValueError), s.applied(tmp_path, s.Mutation("x", "f.rs", "B", "C")):
        pass


def test_reports_are_parsed_and_compared():
    engine = (
        "ARM0 booted in 1.0s (232 virtual insns), 200000 instructions per tick\n"
        "ran, ARM messages 15335, midi\n"
        "digest parts: host 60 arm ac counters 10\n"
        "digest node pno1 2d\ndigest node fx2 12\n"
        "delivery: 15335 messages, pass-and-order digest 6f, content digest 2d, x\n"
    )
    census = "boot: StopPc pc=0xc00 232 virtual insns\ndigest 62 messages 15311 forced 1\n"
    base = s.parse_engine(engine) | s.parse_census(census)
    assert base["host"] == "60" and base["arm"] == "ac" and base["fx2"] == "12"
    assert base["census_messages"] == "62 15311"
    assert s.describe(base, base) == "same"
    assert s.describe(base, base | {"arm": "ff"}) == "same output (ARM state hash differs)"
    assert s.describe(base, base | {"order": "1", "fx2": "2"}) == "moved: order cores(fx2)"
    assert s.describe(base, {}) == "run did not finish"


ENGINE_OK = "ARM messages 1\ndigest parts: host 60 arm ac\n"
CENSUS_OK = "boot: StopPc pc=0 1 virtual insns\ndigest 62 messages 1\n"


def fake_run(results, calls):
    def run(cmd, cwd, timeout):
        calls.append(cmd)
        kind = "build" if cmd[0] == "cargo" else Path(cmd[0]).name
        return results[kind]

    return run


def measured(monkeypatch, tmp_path, **changed):
    results = {"build": (0, "Finished"), "lle_engine_run": (0, ENGINE_OK)}
    results["arm-poll-census"] = (0, CENSUS_OK)
    results |= {k.replace("_census", "-poll-census"): v for k, v in changed.items()}
    calls = []
    monkeypatch.setattr(s, "run", fake_run(results, calls))
    return s.measure(tmp_path, tmp_path, 10), calls


def test_a_failed_command_is_not_reported_as_a_measurement(monkeypatch, tmp_path):
    base, _ = measured(monkeypatch, tmp_path)
    assert s.describe(base, base) == "same"
    faulted, _ = measured(monkeypatch, tmp_path, lle_engine_run=(101, ENGINE_OK))
    assert s.describe(base, faulted) == "run failed (engine exit 101)"
    forced, _ = measured(monkeypatch, tmp_path, arm_census=(1, CENSUS_OK))
    assert s.describe(base, forced) == "moved: census_exit=1"


@pytest.mark.parametrize("build", [(101, "error: x"), (None, "TIMEOUT")])
def test_a_failed_or_timed_out_build_stops_the_run(monkeypatch, tmp_path, build):
    with pytest.raises(RuntimeError, match="build failed"):
        measured(monkeypatch, tmp_path, build=build)


def test_builds_and_runs_use_the_same_target_directory(monkeypatch, tmp_path):
    _, (build, engine, census) = measured(monkeypatch, tmp_path)
    target = Path(build[build.index("--target-dir") + 1])
    assert target == tmp_path / "target"
    assert Path(engine[0]).parent == Path(census[0]).parent == target / "release"
