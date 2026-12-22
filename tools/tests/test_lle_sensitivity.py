import sys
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


@pytest.mark.parametrize(
    ("code", "timeout", "message"),
    [("raise SystemExit(1)", 60, "build failed"), ("import time; time.sleep(30)", 1, "timed out")],
)
def test_a_failed_or_timed_out_build_stops_the_measurement(tmp_path, code, timeout, message):
    with pytest.raises(RuntimeError, match=message):
        s.build_binaries([sys.executable, "-c", code], tmp_path, timeout)


def test_a_successful_build_returns_nothing(tmp_path):
    assert (
        s.build_binaries([sys.executable, "-c", "print('error: not a failure')"], tmp_path, 60)
        is None
    )
