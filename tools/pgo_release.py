#!/usr/bin/env python3
"""Produce a PGO profile for the release build (docs/research/release-lto-pgo.md).

Builds `ns4` and `render_hash` with `-Cprofile-generate`, runs them on synthetic programs only
(no firmware, no `.ns4b`: D20, D128), merges the raw counters with `llvm-profdata` and, under
GitHub Actions, sets `CARGO_ENCODED_RUSTFLAGS` so every later `cargo` step of the job builds
with `-Cprofile-use`. The profile is rebuilt by each release job and is never committed.

Needs `rustup component add llvm-tools`.

Usage: python tools/pgo_release.py --target <triple> [--out target/pgo]
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from collections.abc import Callable, Mapping
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Every `ns4 bench --scenario` name (`Scenario::name` in crates/nord-core/src/bench.rs; a test
# compares the two). All of them train: a function that the training never runs is optimized as
# cold, and leaving these out made `worst-fw-spin` 7.7 % more instructions than without PGO.
SCENARIOS = (
    "worst",
    "typical",
    "idle",
    "release",
    "worst-fw-chorus",
    "worst-fw-spin",
    "organ-bass",
    "organ-bass-fast",
    "organ-farfisa",
)
# EMPIRICAL: enough blocks to reach every per-block path; more did not add functions to train.
BLOCKS = "200"
# Extra `-p` selections to train, one per release build command of `.github/workflows/release.yml`
# (a test compares the two). Profile data is keyed by symbol names, which carry a hash of each
# crate's resolved features, and a GUI or plugin build resolves `nord-core`'s dependencies
# differently from `-p nord-core` alone. VERIFIED: on x86_64 Linux the profile of the lone build
# reached `ns4` and no function of `nd-matrix-1`, the standalone or the plugin (`nm` crate hashes,
# docs/research/release-lto-pgo.md).
GRAPHS = ((), ("nord-gui",), ("nord-plugin",))
# Separator of `CARGO_ENCODED_RUSTFLAGS`, which keeps paths with spaces intact.
SEP = "\x1f"

Run = Callable[..., object]


def training_commands(bin_dir: Path, exe: str, scratch: Path) -> list[list[str]]:
    """The training workload: synthetic engines of the CLI and the golden render segments."""
    ns4 = str(bin_dir / f"ns4{exe}")
    commands = [
        [str(bin_dir / f"render_hash{exe}"), str(scratch / "render.f32le")],
        [ns4, "render-demo"],
    ]
    commands += [[ns4, "bench", "--scenario", s, "--blocks", BLOCKS] for s in SCENARIOS]
    commands += [
        [ns4, "bench", "--gui", "--layers", n, "--churn", "8", "--blocks", BLOCKS]
        for n in ("3", "7")
    ]
    return commands


def rustflags(env: Mapping[str, str], flag: str) -> str:
    """`CARGO_ENCODED_RUSTFLAGS` value: the flags already in `env` plus `flag`."""
    if env.get("CARGO_ENCODED_RUSTFLAGS"):
        flags = env["CARGO_ENCODED_RUSTFLAGS"].split(SEP)
    else:
        flags = env.get("RUSTFLAGS", "").split()
    return SEP.join([*flags, flag])


def profdata_tool(sysroot: Path, target: str, exe: str) -> Path:
    """`llvm-profdata` of the `llvm-tools` rustup component."""
    tool = sysroot / "lib" / "rustlib" / target / "bin" / f"llvm-profdata{exe}"
    if not tool.is_file():
        raise FileNotFoundError(f"{tool} is missing: run `rustup component add llvm-tools`")
    return tool


def build_profile(
    target: str,
    out: Path,
    env: Mapping[str, str],
    sysroot: Path,
    run: Run = subprocess.run,
) -> Path:
    """Instrumented build, training run and merge. Returns the `.profdata` path."""
    exe = ".exe" if "windows" in target else ""
    # Checked first: a missing component must not cost a whole instrumented build.
    tool = profdata_tool(sysroot, target, exe)
    out = out.resolve()
    raw = out / "raw"
    shutil.rmtree(raw, ignore_errors=True)  # stale counters would be merged in
    raw.mkdir(parents=True)
    build_env = {
        **env,
        "CARGO_ENCODED_RUSTFLAGS": rustflags(env, f"-Cprofile-generate={raw}"),
    }
    # One raw file per binary: repeated runs add into it (`%m`), and nothing is overwritten.
    train_env = {**env, "LLVM_PROFILE_FILE": str(raw / "train-%m.profraw")}
    # `--target` keeps build scripts and proc macros uninstrumented; the separate target
    # directory keeps instrumented artifacts away from the release build.
    bin_dir = out / "build" / target / "release"
    for extra in GRAPHS:
        for package, binary in (("nord-core", "ns4"), ("nord-tools", "render_hash")):
            cargo = ["cargo", "build", "--release", "--locked", "--target", target]
            cargo += ["--target-dir", str(out / "build"), "-p", package, "--bin", binary]
            for other in extra:
                cargo += ["-p", other]
            run(cargo, check=True, cwd=ROOT, env=build_env)
        # Before the next graph overwrites the two binaries.
        for command in training_commands(bin_dir, exe, out):
            run(command, check=True, cwd=ROOT, env=train_env, stdout=subprocess.DEVNULL)
    merged = out / "release.profdata"
    run([str(tool), "merge", "-o", str(merged), str(raw)], check=True)
    return merged


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target", required=True, help="target triple of the release build")
    parser.add_argument("--out", type=Path, default=ROOT / "target" / "pgo")
    args = parser.parse_args(argv)
    sysroot = subprocess.run(
        ["rustc", "--print", "sysroot"], check=True, capture_output=True, text=True
    ).stdout.strip()
    profile = build_profile(args.target, args.out, os.environ, Path(sysroot))
    value = rustflags(os.environ, f"-Cprofile-use={profile}")
    github_env = os.environ.get("GITHUB_ENV")
    if github_env:
        with open(github_env, "a", encoding="utf-8", newline="\n") as handle:
            handle.write(f"CARGO_ENCODED_RUSTFLAGS={value}\n")
    print(f"profile: {profile} ({profile.stat().st_size} bytes)")
    print(f'build with: RUSTFLAGS="-Cprofile-use={profile}"')
    return 0


if __name__ == "__main__":
    sys.exit(main())
