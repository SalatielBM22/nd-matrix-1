#!/usr/bin/env python3
"""Decide which CI jobs a pull request needs, from the paths it changes (D272).

Usage: python tools/ci_changes.py pr|main BASE HEAD   (writes `key=value` lines for $GITHUB_OUTPUT)

`pr` is a pull request, `main` a push to `main` (BASE is the previous tip).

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

`v*` tags and manual runs never call this script: they run everything on all three.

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

# Prefixes (plus BUNDLE_FILES) whose changes can alter the Rust build or tests on macOS.
MACOS_PREFIXES = ("crates/", "vendor/", ".cargo/", ".github/workflows/ci.yml", ".github/actions/")

UBUNTU, WINDOWS, MACOS = "ubuntu-24.04", "windows-latest", "macos-latest"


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
    return any(p in BUNDLE_FILES or p.startswith(MACOS_PREFIXES) for p in paths)


def classify(paths: list[str], event: str) -> dict[str, str]:
    """Map changed paths to the `key=value` outputs described in the module docstring."""
    on_main = event == "main"
    rust = on_main or needs_rust(paths)
    rust_os = [UBUNTU, WINDOWS]
    if on_main and touches_macos(paths):
        rust_os.append(MACOS)
    # Never empty: a matrix with no entries is an error even for a job that is skipped.
    bundle_os = [UBUNTU]
    if on_main:
        bundle_os.append(WINDOWS)
        if touches_bundle(paths):
            bundle_os.append(MACOS)
    elif rust and touches_bundle(paths):
        bundle_os.append(WINDOWS)
    return {
        "rust": "true" if rust else "false",
        "rust_os": json.dumps(rust_os),
        "bundle_os": json.dumps(bundle_os),
    }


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
    if len(argv) != 4 or argv[1] not in ("pr", "main"):
        print(__doc__)
        return 2
    paths = changed_paths(argv[2], argv[3])
    for key, value in classify(paths, argv[1]).items():
        print(f"{key}={value}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
