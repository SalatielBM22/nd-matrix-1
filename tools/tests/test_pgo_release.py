"""Tests for the release PGO profile builder. No compiler runs: `run` is a recorder."""

import re
from pathlib import Path

import pgo_release as pgo
import pytest

ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-pc-windows-msvc"


def fake_sysroot(tmp_path, exe=".exe", target=TARGET):
    tool = tmp_path / "sysroot" / "lib" / "rustlib" / target / "bin" / f"llvm-profdata{exe}"
    tool.parent.mkdir(parents=True)
    tool.write_text("")
    return tmp_path / "sysroot"


def test_scenarios_match_the_bench():
    source = (ROOT / "crates/nord-core/src/bench.rs").read_text(encoding="utf-8")
    body = source.split("pub fn name(self)")[1].split("pub fn parse")[0]
    assert set(re.findall(r'=> "([a-z-]+)"', body)) == set(pgo.SCENARIOS)


def test_training_uses_only_synthetic_workloads(tmp_path):
    commands = pgo.training_commands(tmp_path, "", tmp_path)
    words = [w for c in commands for w in c]
    assert not [w for w in words if w.startswith("--backup") or ".ns4" in w]
    assert [c for c in commands if "--gui" in c]
    assert Path(commands[0][0]).name == "render_hash"


@pytest.mark.parametrize(
    "env, expected",
    [
        ({}, ["-Cx"]),
        ({"RUSTFLAGS": "-Da -Db"}, ["-Da", "-Db", "-Cx"]),
        ({"RUSTFLAGS": "-Da", "CARGO_ENCODED_RUSTFLAGS": "-De f"}, ["-De f", "-Cx"]),
    ],
)
def test_rustflags_keep_what_was_set(env, expected):
    assert pgo.rustflags(env, "-Cx").split(pgo.SEP) == expected


def test_build_profile_instruments_trains_and_merges(tmp_path):
    calls = []
    out = tmp_path / "out"
    (out / "raw").mkdir(parents=True)
    (out / "raw" / "stale.profraw").write_text("old")

    merged = pgo.build_profile(
        TARGET, out, {}, fake_sysroot(tmp_path), run=lambda c, **kw: calls.append((c, kw))
    )

    assert not (out / "raw" / "stale.profraw").exists()
    builds = [(c, kw) for c, kw in calls if c[0] == "cargo"]
    assert len(builds) == 2 * len(pgo.GRAPHS)
    for command, kw in builds:
        assert command[command.index("--target") + 1] == TARGET
        assert kw["env"]["CARGO_ENCODED_RUSTFLAGS"] == f"-Cprofile-generate={out / 'raw'}"
    training = [(c, kw) for c, kw in calls[:-1] if c[0] != "cargo"]
    assert len(training) == len(pgo.GRAPHS) * len(pgo.training_commands(out, "", out))
    assert all("CARGO_ENCODED_RUSTFLAGS" not in kw["env"] for _, kw in training)
    assert all(kw["env"]["LLVM_PROFILE_FILE"].endswith("%m.profraw") for _, kw in training)
    assert all(c[0].endswith(".exe") for c, _ in training)
    assert calls[-1][0][1:] == ["merge", "-o", str(merged), str(out / "raw")]
    assert all(kw["check"] for _, kw in calls)


def test_missing_llvm_tools_fails_before_building(tmp_path):
    calls = []
    with pytest.raises(FileNotFoundError, match="llvm-tools"):
        pgo.build_profile(TARGET, tmp_path, {}, tmp_path, run=lambda c, **kw: calls.append(c))
    assert calls == []


def test_main_exports_the_flag_to_github_env(tmp_path, monkeypatch):
    profile = tmp_path / "release.profdata"
    profile.write_bytes(b"x")
    env_file = tmp_path / "github_env"
    monkeypatch.setenv("GITHUB_ENV", str(env_file))
    monkeypatch.delenv("RUSTFLAGS", raising=False)
    monkeypatch.delenv("CARGO_ENCODED_RUSTFLAGS", raising=False)
    monkeypatch.setattr(pgo, "build_profile", lambda *a: profile)
    monkeypatch.setattr(pgo.subprocess, "run", lambda *a, **kw: type("R", (), {"stdout": "x\n"}))

    assert pgo.main(["--target", TARGET]) == 0
    assert env_file.read_text() == f"CARGO_ENCODED_RUSTFLAGS=-Cprofile-use={profile}\n"


def test_release_workflow_profiles_before_it_builds():
    text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    assert "components: llvm-tools" in text
    profile = text.index("tools/pgo_release.py")
    assert profile < text.index("cargo build --release --locked")
    assert profile < text.index("cargo xtask bundle")


def test_every_release_package_graph_is_trained():
    text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    built = set(re.findall(r"cargo build --release [^\n]*-p (\S+) --bin", text))
    built |= set(re.findall(r"cargo xtask bundle (\S+)", text))
    assert built == {"nord-core"} | {p for graph in pgo.GRAPHS for p in graph}
