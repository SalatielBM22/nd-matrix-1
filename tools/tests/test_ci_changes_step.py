"""The classify step of ci.yml picks the runners for each event."""

import json
import os
import shutil
import subprocess
import textwrap
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
CI_YML = ROOT / ".github" / "workflows" / "ci.yml"


def step_script() -> str:
    step = CI_YML.read_text(encoding="utf-8").split("        id: classify\n", 1)[1]
    block = step.split("        run: |\n", 1)[1].split("\n\n  rust:\n", 1)[0]
    return textwrap.dedent(block)


@pytest.mark.skipif(
    os.name == "nt" or shutil.which("bash") is None, reason="runs the bash script of an Ubuntu job"
)
@pytest.mark.parametrize(
    "event,ref,before",
    [
        ("workflow_dispatch", "refs/heads/main", ""),
        ("push", "refs/heads/main", "0" * 40),  # no previous tip to diff against
    ],
)
def test_manual_runs_and_unknown_bases_run_all_three(tmp_path, event, ref, before):
    output = tmp_path / "output"
    env = {
        **os.environ,
        "EVENT": event,
        "REF": ref,
        "BEFORE": before,
        "AFTER": "HEAD",
        "RUNNER_TEMP": str(tmp_path),
        "GITHUB_OUTPUT": str(output),
    }
    subprocess.run(
        ["bash", "-e", "-o", "pipefail", "-c", step_script()], env=env, cwd=ROOT, check=True
    )
    values = dict(line.split("=", 1) for line in output.read_text().splitlines())
    assert [values[k] for k in ("rust", "bundle", "python", "licenses", "notices")] == ["true"] * 5
    for key in ("rust_os", "bundle_os"):
        assert json.loads(values[key]) == ["ubuntu-24.04", "windows-latest", "macos-latest"]
