"""release.yml installs cargo-about from a pinned upstream binary (docs/research/ci-speed.md)."""

import hashlib
import io
import os
import re
import shutil
import subprocess
import sys
import tarfile
import textwrap
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
RELEASE = (WORKFLOWS / "release.yml").read_text(encoding="utf-8")
VERSION = "0.8.4"


def step_script() -> str:
    """The `run:` block of the install step, with the matrix expression resolved for Linux."""
    step = RELEASE.split("- name: Install cargo-about (pinned binary)\n", 1)[1]
    block = step.split("run: |\n", 1)[1].split("\n\n", 1)[0]
    return textwrap.dedent(block).replace("${{ matrix.exe }}", "")


def test_every_release_target_has_a_pinned_digest():
    targets = re.findall(r"^            target: (\S+)$", RELEASE, re.M)
    digests = re.findall(r"^            about_sha256: ([0-9a-f]{64})$", RELEASE, re.M)
    triples = re.findall(r"^            about_triple: (\S+)$", RELEASE, re.M)
    assert len(targets) == 3
    assert len(set(digests)) == len(digests) == len(triples) == len(targets)


def test_release_and_ci_use_the_same_cargo_about_version():
    ci = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
    for text in (RELEASE, ci):
        assert f"CARGO_ABOUT_VERSION: '{VERSION}'" in text


@pytest.mark.skipif(sys.platform == "win32", reason="runs the step with a POSIX shell script stub")
@pytest.mark.parametrize("tampered", [False, True])
def test_install_step_only_installs_an_archive_that_matches_its_digest(tmp_path, tampered):
    name = f"cargo-about-{VERSION}-test-triple"
    archive = tmp_path / "upstream.tar.gz"
    with tarfile.open(archive, "w:gz") as tar:
        payload = b"#!/bin/sh\n"
        info = tarfile.TarInfo(f"{name}/cargo-about")
        info.size = len(payload)
        info.mode = 0o755
        tar.addfile(info, io.BytesIO(payload))
    stubs = tmp_path / "stubs"
    stubs.mkdir()
    curl = stubs / "curl"
    # Stands in for the download: copies the synthetic archive to the `-o` argument.
    curl.write_text(
        f'#!/bin/sh\nwhile [ "$1" != -o ]; do shift; done\ncp "{archive}" "$2"\n', encoding="utf-8"
    )
    curl.chmod(0o755)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    env = {
        **os.environ,
        "PATH": f"{stubs}{os.pathsep}{os.environ['PATH']}",
        "HOME": str(tmp_path / "home"),
        "RUNNER_TEMP": str(tmp_path),
        "CARGO_ABOUT_VERSION": VERSION,
        "TRIPLE": "test-triple",
        "SHA256": "0" * 64 if tampered else digest,
    }

    result = subprocess.run([shutil.which("bash"), "-c", step_script()], env=env, check=False)

    installed = tmp_path / "home" / ".cargo" / "bin" / "cargo-about"
    assert (result.returncode != 0) == tampered
    assert installed.exists() != tampered
