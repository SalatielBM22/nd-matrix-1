#!/usr/bin/env python3
"""Decide which CI jobs a pull request needs, from the paths it changes (D272).

Usage (writes `key=value` lines for $GITHUB_OUTPUT):
  python tools/ci_changes.py pr|main BASE HEAD
  python tools/ci_changes.py tag OWNER/REPO SHA     (needs `gh` and GH_TOKEN)

`pr` is a pull request, `main` a push to `main` (BASE is the previous tip), `tag` a `v*` tag push.

Decision D272 in docs/decisions/; measurements in docs/research/ci-speed.md.

Outputs:

* `rust`: `true` unless every changed path of a pull request is Markdown under `docs/` or at
  the repository root that no Rust test reads. Tests read `docs/research/data/**`,
  `docs/research/sharc-*/**`, the two Markdown files in `READ_BY_TESTS` and `.beans/`
  (`nord-panel` checks that bean ids exist), so those still run the Rust jobs. Always `true`
  on `main`.
* `rust_os`: JSON list of the runners that run fmt, clippy and tests. Pull requests use Ubuntu
  and Windows, never macOS. `main` adds macOS when a path that can change the Rust build
  (crates, vendor, manifests, cargo or CI configuration) changed.
* `bundle_os`: JSON list of the runners that build the CLAP/VST3 bundle. Ubuntu always builds
  it (the `bundle` job is skipped when `rust` is false). Windows: every `main` push, and pull
  requests that change a path that can change the bundling. macOS: `main` pushes only, on the
  same paths.

* `bundle`, `python`, `licenses`, `notices`: `false` to skip that job.

A `v*` tag skips each job that already passed for the same commit in a successful CI run of a
push to `main`; a job that was skipped there (macOS) or any doubt (run in progress or failed,
API error) runs it. Manual runs never call this script: they run everything on all three.

The logic works on plain path lists; git is only used to list the diff.
"""

from __future__ import annotations

import json
import subprocess
import sys

# Markdown files that Rust tests `include_str!` or open (checked with `grep -rn` over crates/).
READ_BY_TESTS = frozenset({"docs/gui-testing.md", "docs/guides/commands.md"})

# Prefixes whose changes can alter bundling or packaging on Windows and macOS.
BUNDLE_PREFIXES = (
    "crates/nord-plugin/",
    "crates/nord-core/",
    "crates/nord-lle/",
    "crates/nord-gui/",
    "crates/nord-panel/",
    "crates/xtask/",
    "vendor/",
    ".cargo/",
    ".github/workflows/ci.yml",
    ".github/actions/",
)
BUNDLE_FILES = frozenset(
    {"Cargo.toml", "Cargo.lock", "bundler.toml", "rust-toolchain.toml", "rust-toolchain"}
)

# Prefixes (plus BUNDLE_FILES and READ_BY_TESTS) whose changes can alter the Rust build or tests
# on macOS. `.beans/` is left out on purpose: almost every PR touches it, and the one test that
# reads it (bean ids in `nord-panel`) does not depend on the OS.
MACOS_PREFIXES = (
    "crates/",
    "vendor/",
    ".cargo/",
    ".github/workflows/ci.yml",
    ".github/actions/",
    "docs/research/data/",
    "docs/research/sharc-",
    "tools/oracle_scenarios/",
)

UBUNTU, WINDOWS, MACOS = "ubuntu-24.04", "windows-latest", "macos-latest"
ALL_OS = (UBUNTU, WINDOWS, MACOS)

# Job names of ci.yml (a test compares them), used to find what `main` already passed.
RUST_JOB = "Rust DSP & CBIN Core ({})"
BUNDLE_JOB = "Bundle CLAP & VST3 ({})"
SINGLE_JOBS = {
    "python": "Python Tools & Unit-Test Ratchet",
    "licenses": "No copyleft crate in the shipped plugin tree",
    "notices": "Third-party license notices are complete (cargo-about)",
}


def is_rust_irrelevant(path: str) -> bool:
    """True when `path` is documentation or tracking that no Rust test reads."""
    if path in READ_BY_TESTS:
        return False
    if path.endswith(".md") and (path.startswith("docs/") or "/" not in path):
        return True
    return False


def needs_rust(paths: list[str]) -> bool:
    """True when at least one changed path can affect the Rust build or tests."""
    return any(not is_rust_irrelevant(p) for p in paths)


def touches_bundle(paths: list[str]) -> bool:
    """True when a changed path can affect the plugin bundle on Windows or macOS."""
    return any(p in BUNDLE_FILES or p.startswith(BUNDLE_PREFIXES) for p in paths)


def touches_macos(paths: list[str]) -> bool:
    """True when a changed path can affect the Rust build or tests on macOS."""
    files = BUNDLE_FILES | READ_BY_TESTS
    return any(p in files or p.startswith(MACOS_PREFIXES) for p in paths)


def classify(paths: list[str], event: str) -> dict[str, str]:
    """Map changed paths to the `key=value` outputs described in the module docstring."""
    on_main = event == "main"
    rust = on_main or needs_rust(paths)
    rust_os = [UBUNTU, WINDOWS]
    if on_main and touches_macos(paths):
        rust_os.append(MACOS)
    bundle_os = [UBUNTU]
    if on_main:
        bundle_os.append(WINDOWS)
        if touches_bundle(paths):
            bundle_os.append(MACOS)
    elif rust and touches_bundle(paths):
        bundle_os.append(WINDOWS)
    return outputs(rust_os if rust else [], bundle_os if rust else [], set(SINGLE_JOBS))


def outputs(rust_os: list[str], bundle_os: list[str], single: set[str]) -> dict[str, str]:
    """The job outputs for the runners and single jobs that still have to run."""
    # Never an empty list: a matrix with no entries is an error even for a skipped job.
    result = {
        "rust": "true" if rust_os else "false",
        "rust_os": json.dumps(rust_os or [UBUNTU]),
        "bundle": "true" if bundle_os else "false",
        "bundle_os": json.dumps(bundle_os or [UBUNTU]),
    }
    for key in SINGLE_JOBS:
        result[key] = "true" if key in single else "false"
    return result


def plan_tag(passed: set[str]) -> dict[str, str]:
    """Run on a tag only the jobs whose name is not in `passed`."""
    return outputs(
        [os for os in ALL_OS if RUST_JOB.format(os) not in passed],
        [os for os in ALL_OS if BUNDLE_JOB.format(os) not in passed],
        {key for key, name in SINGLE_JOBS.items() if name not in passed},
    )


def gh_api(path: str) -> dict:
    out = subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def passed_on_main(repo: str, sha: str, api=gh_api) -> set[str]:
    """Names of the jobs that passed in successful `main` push runs of CI for `sha`.

    Any API or format error returns an empty set, so the tag runs everything.
    """
    try:
        runs = api(
            f"repos/{repo}/actions/workflows/ci.yml/runs"
            f"?head_sha={sha}&branch=main&event=push&status=success"
        )["workflow_runs"]
        passed = set()
        for run in runs:
            same = run["head_sha"] == sha and run["head_branch"] == "main"
            if not (same and run["event"] == "push" and run["conclusion"] == "success"):
                continue
            jobs = api(f"repos/{repo}/actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
            passed |= {job["name"] for job in jobs if job["conclusion"] == "success"}
        return passed
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError, TypeError) as error:
        print(f"cannot read the main runs, running everything: {error}", file=sys.stderr)
        return set()


def changed_paths(base: str, head: str) -> list[str]:
    """List the paths changed between `base` and `head` (three-dot: the PR's own changes).

    `--no-renames` lists both sides of a rename: with rename detection only the destination
    shows, so moving a Rust file to `docs/x.md` would look like a docs-only change.
    """
    out = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", f"{base}...{head}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [line for line in out.splitlines() if line]


def main(argv: list[str]) -> int:
    if len(argv) != 4 or argv[1] not in ("pr", "main", "tag"):
        print(__doc__)
        return 2
    if argv[1] == "tag":
        result = plan_tag(passed_on_main(argv[2], argv[3]))
    else:
        result = classify(changed_paths(argv[2], argv[3]), argv[1])
    for key, value in result.items():
        print(f"{key}={value}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
