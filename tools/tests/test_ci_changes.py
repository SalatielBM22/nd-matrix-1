"""Tests for tools/ci_changes.py (which CI jobs a PR needs)."""

import json
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import ci_changes as cc  # noqa: E402


def test_docs_and_beans_only_skip_rust():
    paths = [
        "docs/ROADMAP.md",
        "docs/research/ci-speed.md",
        "README.md",
    ]
    assert not cc.needs_rust(paths)
    out = cc.classify(paths, "pr")
    assert out["rust"] == "false"
    assert json.loads(out["bundle_os"]) == ["ubuntu-24.04"]


def test_beans_run_rust_because_nord_panel_tests_read_them():
    assert cc.needs_rust([".beans/ns4-abcd--task.md"])


def test_markdown_read_by_tests_still_runs_rust():
    for path in ("docs/gui-testing.md", "docs/guides/commands.md"):
        assert cc.needs_rust([path]), path


def test_data_files_under_docs_run_rust():
    for path in (
        "docs/research/data/b3-key-weights.csv",
        "docs/research/sharc-seq/census_cases.txt",
        "docs/research/arm-edit-params.csv",
    ):
        assert cc.needs_rust([path]), path


def test_any_code_path_runs_rust_even_with_docs():
    assert cc.needs_rust(["docs/PRD.md", "crates/nord-core/src/lib.rs"])
    assert cc.needs_rust([".github/workflows/ci.yml"])
    assert cc.needs_rust(["Cargo.lock"])
    assert cc.needs_rust(["tools/check_tests.py"])


def test_nested_markdown_outside_docs_is_not_skipped():
    assert cc.needs_rust(["crates/nord-core/README.md"])
    assert cc.needs_rust([".agents/rules/testing.md"])


def test_empty_diff_skips_rust():
    assert not cc.needs_rust([])


def test_sharc_change_bundles_on_ubuntu_only():
    out = cc.classify(["crates/nord-sharc/src/lib.rs"], "pr")
    assert out["rust"] == "true"
    assert json.loads(out["bundle_os"]) == ["ubuntu-24.04"]


def test_pr_bundles_windows_for_plugin_gui_xtask_and_manifests():
    for path in (
        "crates/nord-plugin/src/lib.rs",
        "crates/nord-core/src/lib.rs",
        "crates/nord-lle/src/lib.rs",
        "bundler.toml",
        ".github/actions/linux-deps/action.yml",
        "crates/nord-gui/src/main.rs",
        "crates/nord-panel/src/lib.rs",
        "crates/xtask/src/main.rs",
        "Cargo.toml",
        "Cargo.lock",
        "vendor/nih_plug_egui/src/lib.rs",
        ".github/workflows/ci.yml",
    ):
        assert json.loads(cc.classify([path], "pr")["bundle_os"]) == [cc.UBUNTU, cc.WINDOWS], path


def test_changed_paths_lists_the_three_dot_diff(tmp_path, monkeypatch):
    def git(*args):
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init", "-q", "-b", "main")
    git("config", "user.email", "t@example.com")
    git("config", "user.name", "t")
    (tmp_path / "a.txt").write_text("a")
    git("add", ".")
    git("commit", "-q", "-m", "base")
    git("checkout", "-q", "-b", "topic")
    (tmp_path / "b.txt").write_text("b")
    git("add", ".")
    git("commit", "-q", "-m", "topic")
    git("checkout", "-q", "main")
    (tmp_path / "c.txt").write_text("c")
    git("add", ".")
    git("commit", "-q", "-m", "main moves on")
    monkeypatch.chdir(tmp_path)
    assert cc.changed_paths("main", "topic") == ["b.txt"]


def test_a_rename_out_of_rust_code_runs_rust(tmp_path, monkeypatch):
    def git(*args):
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init", "-q", "-b", "main")
    git("config", "user.email", "t@example.com")
    git("config", "user.name", "t")
    src = tmp_path / "crates" / "a" / "src"
    src.mkdir(parents=True)
    (src / "lib.rs").write_text("pub fn f() -> u32 { 1 }\n" * 20)
    (tmp_path / "docs").mkdir()
    git("add", ".")
    git("commit", "-q", "-m", "base")
    git("checkout", "-q", "-b", "topic")
    git("mv", "crates/a/src/lib.rs", "docs/notes.md")
    git("commit", "-q", "-m", "move code into docs")
    monkeypatch.chdir(tmp_path)
    paths = cc.changed_paths("main", "topic")
    assert "crates/a/src/lib.rs" in paths
    assert cc.needs_rust(paths)


def test_main_prints_key_value_lines(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(cc, "changed_paths", lambda base, head: ["docs/PRD.md"])
    assert cc.main(["ci_changes.py", "pr", "base", "head"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines == [
        "rust=false",
        'rust_os=["ubuntu-24.04"]',
        "bundle=false",
        'bundle_os=["ubuntu-24.04"]',
        "python=true",
        "licenses=true",
        "notices=true",
    ]
    assert cc.main(["ci_changes.py"]) == 2
    assert cc.main(["ci_changes.py", "nightly", "base", "head"]) == 2


def test_a_failing_git_diff_raises_so_the_ci_step_fails_closed(monkeypatch):
    def boom(*args, **kwargs):
        raise subprocess.CalledProcessError(128, "git")

    monkeypatch.setattr(cc.subprocess, "run", boom)
    try:
        cc.main(["ci_changes.py", "pr", "no-such-base", "no-such-head"])
    except subprocess.CalledProcessError:
        return
    raise AssertionError("a failed git diff must not look like an empty, docs-only change")


def test_a_pull_request_never_uses_macos():
    out = cc.classify(["Cargo.lock", "crates/nord-plugin/src/lib.rs"], "pr")
    assert cc.MACOS not in json.loads(out["rust_os"]) + json.loads(out["bundle_os"])


def test_main_runs_macos_for_paths_that_change_the_rust_build():
    for path in ("crates/nord-sharc/src/lib.rs", "Cargo.lock", ".github/workflows/ci.yml"):
        assert cc.MACOS in json.loads(cc.classify([path], "main")["rust_os"]), path


def test_main_runs_macos_for_files_that_rust_tests_read():
    for path in [
        "docs/research/data/table.csv",
        "docs/research/sharc-loops/words.txt",
        "tools/oracle_scenarios/two_frames.scn",
        "docs/gui-testing.md",
    ]:
        assert cc.MACOS in json.loads(cc.classify([path], "main")["rust_os"]), path


def test_main_skips_macos_but_nothing_else_for_other_paths():
    out = cc.classify(["docs/PRD.md", "tools/check_tests.py", ".beans/ns4-a--b.md"], "main")
    assert out["rust"] == "true"
    assert json.loads(out["rust_os"]) == [cc.UBUNTU, cc.WINDOWS]
    assert json.loads(out["bundle_os"]) == [cc.UBUNTU, cc.WINDOWS]


def test_main_bundles_macos_only_for_bundle_paths():
    sharc = cc.classify(["crates/nord-sharc/src/lib.rs"], "main")
    plugin = cc.classify(["crates/nord-plugin/src/lib.rs"], "main")
    assert cc.MACOS not in json.loads(sharc["bundle_os"])
    assert cc.MACOS in json.loads(plugin["bundle_os"])


SHA = "a" * 40


def fake_api(run_over=None, jobs=()):
    run = {
        "id": 7,
        "head_sha": SHA,
        "head_branch": "main",
        "event": "push",
        "conclusion": "success",
    }
    run.update(run_over or {})

    def api(path):
        if "/workflows/ci.yml/runs" in path:
            assert f"head_sha={SHA}" in path
            return {"workflow_runs": [run]}
        return {"jobs": [{"name": n, "conclusion": c} for n, c in jobs]}

    return api


def test_a_tag_skips_only_what_passed_on_main():
    jobs = [(cc.RUST_JOB.format(cc.UBUNTU), "success"), (cc.RUST_JOB.format(cc.WINDOWS), "success")]
    jobs += [(cc.RUST_JOB.format(cc.MACOS), "skipped"), (cc.SINGLE_JOBS["python"], "success")]
    out = cc.plan_tag(cc.passed_on_main("o/r", SHA, fake_api(jobs=jobs)))
    assert out["rust"] == "true"
    assert json.loads(out["rust_os"]) == [cc.MACOS]
    assert out["python"] == "false"
    assert out["licenses"] == "true"


def test_a_tag_with_everything_passed_runs_nothing_and_keeps_matrices_valid():
    names = [cc.RUST_JOB.format(o) for o in cc.ALL_OS] + [
        cc.BUNDLE_JOB.format(o) for o in cc.ALL_OS
    ]
    out = cc.plan_tag(set(names) | set(cc.SINGLE_JOBS.values()))
    assert [out[k] for k in ("rust", "bundle", "python", "licenses", "notices")] == ["false"] * 5
    assert json.loads(out["rust_os"]) and json.loads(out["bundle_os"])


@pytest.mark.parametrize(
    "over",
    [
        {"conclusion": "failure"},
        {"conclusion": None},
        {"head_branch": "topic"},
        {"event": "pull_request"},
        {"head_sha": "b" * 40},
    ],
)
def test_a_run_that_is_not_a_green_main_push_of_this_commit_counts_for_nothing(over):
    api = fake_api(over, [(cc.SINGLE_JOBS["python"], "success")])
    assert cc.passed_on_main("o/r", SHA, api) == set()


def test_an_api_error_runs_everything():
    def api(path):
        raise subprocess.CalledProcessError(1, "gh")

    out = cc.plan_tag(cc.passed_on_main("o/r", SHA, api))
    assert json.loads(out["rust_os"]) == list(cc.ALL_OS)
    assert out["python"] == "true"


def test_job_names_match_ci_yml():
    text = (Path(__file__).resolve().parents[2] / ".github/workflows/ci.yml").read_text("utf-8")
    for template in (cc.RUST_JOB, cc.BUNDLE_JOB):
        assert f"name: {template.format('${{ matrix.os }}')}\n" in text
    for name in cc.SINGLE_JOBS.values():
        assert f"name: {name}\n" in text
