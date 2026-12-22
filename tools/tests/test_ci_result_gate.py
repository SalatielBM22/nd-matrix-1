"""The `CI result` job of ci.yml passes only when every needed job passed or was skipped."""

import os
import pathlib
import shutil
import subprocess
import textwrap

import pytest

CI_YML = pathlib.Path(__file__).resolve().parents[2] / ".github" / "workflows" / "ci.yml"


def gate_script() -> str:
    """The `run` block of the last step of the `ci-result` job (the last job in the file)."""
    job = CI_YML.read_text(encoding="utf-8").split("\n  ci-result:\n", 1)[1]
    return textwrap.dedent(job.rsplit("\n        run: |\n", 1)[1])


def run_gate(results: str) -> int:
    env = {**os.environ, "RESULTS": results}
    return subprocess.run(["bash", "-e", "-c", gate_script()], env=env, check=False).returncode


needs_bash = pytest.mark.skipif(
    os.name == "nt" or shutil.which("bash") is None, reason="runs the bash script of an Ubuntu job"
)


@needs_bash
def test_passed_and_skipped_jobs_pass():
    assert run_gate("success success skipped") == 0


@needs_bash
@pytest.mark.parametrize("bad", ["failure", "cancelled", "abandoned"])
def test_any_other_result_fails(bad):
    assert run_gate(f"success {bad} skipped") == 1
