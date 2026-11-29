#!/usr/bin/env python3
"""Decide which CI jobs a pull request needs, from the paths it changes (D267).

Usage: python tools/ci_changes.py BASE HEAD   (writes `key=value` lines for $GITHUB_OUTPUT)

Outputs:

* `rust`: `true` unless every changed path is documentation or task tracking that no Rust
  test reads. Tests read `docs/research/data/**`, `docs/research/sharc-*/**` and the two
  Markdown files in `READ_BY_TESTS`, so those still run the full Rust matrix. Pushes to
  `main` and `v*` tags never call this script: they always run everything.
* `bundle_os`: JSON list of the runners that build the CLAP/VST3 bundle. Ubuntu always builds
  it when Rust runs; Windows and macOS only when a path that can change the bundling
  (plugin, GUI, panel, xtask, dependency or workflow files) changed.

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
    "crates/nord-gui/",
    "crates/nord-panel/",
    "crates/xtask/",
    "vendor/",
    ".cargo/",
    ".github/workflows/ci.yml",
)
BUNDLE_FILES = frozenset({"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain"})

ALL_OS = ["ubuntu-24.04", "windows-latest", "macos-latest"]


def is_rust_irrelevant(path: str) -> bool:
    """True when `path` is documentation or tracking that no Rust test reads."""
    if path in READ_BY_TESTS:
        return False
    if path.startswith(".beans/"):
        return True
    if path.endswith(".md") and (path.startswith("docs/") or "/" not in path):
        return True
    return False


def needs_rust(paths: list[str]) -> bool:
    """True when at least one changed path can affect the Rust build or tests."""
    return any(not is_rust_irrelevant(p) for p in paths)


def touches_bundle(paths: list[str]) -> bool:
    """True when a changed path can affect the plugin bundle on Windows or macOS."""
    return any(p in BUNDLE_FILES or p.startswith(BUNDLE_PREFIXES) for p in paths)


def classify(paths: list[str]) -> dict[str, str]:
    """Map changed paths to the `key=value` outputs described in the module docstring."""
    rust = needs_rust(paths)
    if not rust:
        bundle_os: list[str] = []
    elif touches_bundle(paths):
        bundle_os = list(ALL_OS)
    else:
        bundle_os = ALL_OS[:1]
    return {"rust": "true" if rust else "false", "bundle_os": json.dumps(bundle_os)}


def changed_paths(base: str, head: str) -> list[str]:
    """List the paths changed between `base` and `head` (three-dot: the PR's own changes)."""
    out = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...{head}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [line for line in out.splitlines() if line]


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__)
        return 2
    paths = changed_paths(argv[1], argv[2])
    for key, value in classify(paths).items():
        print(f"{key}={value}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
