"""Resume of the simulator batches (`docs/research/sharc-seq/resume.py`, `census_diff.run_sim`).

No simulator: `subprocess.Popen` is replaced by a fake `sim_batch.py` that writes one line per case,
honours `--resume`, and can crash after a given number of cases."""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SEQ = os.path.join(HERE, "..", "..", "docs", "research", "sharc-seq")
sys.path.insert(0, SEQ)
sys.path.insert(0, os.path.join(HERE, ".."))

import census_diff as cd  # noqa: E402
import resume  # noqa: E402


def write(path, data: bytes):
    with open(path, "wb") as f:
        f.write(data)


def test_resume_point_counts_complete_lines_and_trims_a_partial_one(tmp_path):
    p = str(tmp_path / "o.txt")
    assert resume.resume_point(p) == 0, "no file yet"
    write(p, b"AA\nBB\nCC")
    assert resume.complete_lines(p) == 2
    assert open(p, "rb").read() == b"AA\nBB\nCC", "counting alone leaves the file"
    assert resume.resume_point(p) == 2
    assert open(p, "rb").read() == b"AA\nBB\n", (
        "partial line cut so the next write starts a fresh line"
    )
    write(p, b"AA\r\nBB\r\n")
    assert resume.resume_point(p) == 2, "Windows line ends"


def test_shard_complete_and_same_cases(tmp_path):
    o, c = str(tmp_path / "o.txt"), str(tmp_path / "c.txt")
    write(o, b"1\n2\n")
    assert resume.shard_complete(o, 2) and not resume.shard_complete(o, 3)
    assert not resume.same_cases(c, "x"), "no case file"
    write(c, b"x")
    assert resume.same_cases(c, "x") and not resume.same_cases(c, "y")
    resume.discard(o)
    resume.discard(o)  # already gone: no error
    assert not os.path.exists(o)


def test_split_shards_covers_every_case_once(tmp_path):
    p = str(tmp_path / "cases.txt")
    write(p, b"scr 0\n" + b"".join(b"c%d\n" % k for k in range(7)))
    shards = cd.split_shards(p, 3)
    assert [n for _, n in shards] == [3, 3, 1]
    assert all(t.startswith("scr 0\n") for t, _ in shards)
    body = [ln for t, _ in shards for ln in t.split("\n")[1:] if ln]
    assert body == ["c%d" % k for k in range(7)]
    assert cd.split_shards(p, 1)[0][1] == 7
    write(p, b"scr 0\n")
    assert cd.split_shards(p, 4) == [], "header only: no shard, no crash"


class FakeSim:
    """Stands in for the `sim_batch.py` process that `run_sim` starts."""

    def __init__(self, crash_after=None):
        self.calls = []
        self.crash_after = crash_after  # first run of each shard stops after this many new cases

    def __call__(self, cmd, **_kw):
        cases, out = cmd[3], cmd[cmd.index("--output") + 1]
        resumed = "--resume" in cmd
        self.calls.append((os.path.basename(out), resumed))
        n = len([ln for ln in open(cases).read().split("\n")[1:] if ln])
        done = resume.resume_point(out) if resumed else 0
        stop = n
        crash = self.crash_after is not None and len(self.calls) <= self.n_shards
        if crash:
            stop = min(n, done + self.crash_after)
        with open(out, "a" if resumed else "w") as f:
            for k in range(done, stop):
                f.write("result %s %d\n" % (os.path.basename(cases), k))
        return self._proc(1 if stop < n else 0)

    @staticmethod
    def _proc(code):
        class P:
            def wait(self):
                return code

        return P()


def run(tmp_path, monkeypatch, fake, jobs=2, n=6, **kw):
    cases = str(tmp_path / "cases.txt")
    write(cases, b"scr 0\n" + b"".join(b"c%d\n" % k for k in range(n)))
    fake.n_shards = min(jobs, n)
    monkeypatch.setattr(cd.subprocess, "Popen", fake)
    cd.run_sim("x.dxe", cases, str(tmp_path / "sim.txt"), jobs, **kw)
    return open(tmp_path / "sim.txt").read().split("\n")[:-1]


def test_a_clean_run_merges_the_shards_in_case_order(tmp_path, monkeypatch):
    fake = FakeSim()
    lines = run(tmp_path, monkeypatch, fake)
    assert lines == ["result cases.txt.0 %d" % k for k in range(3)] + [
        "result cases.txt.1 %d" % k for k in range(3)
    ]
    assert [r for _, r in fake.calls] == [False, False], "fresh run: sim_batch overwrites"


def test_a_crashed_shard_is_restarted_with_resume_and_loses_nothing(tmp_path, monkeypatch):
    fake = FakeSim(crash_after=2)
    lines = run(tmp_path, monkeypatch, fake)
    assert len(lines) == 6
    assert [ln.split()[-1] for ln in lines] == ["0", "1", "2", "0", "1", "2"], (
        "each case exactly once"
    )
    assert [r for _, r in fake.calls] == [False, False, True, True], "second round resumes"


def test_giving_up_keeps_the_partial_shards_for_a_later_resume_run(tmp_path, monkeypatch):
    fake = FakeSim(crash_after=1)
    try:
        run(tmp_path, monkeypatch, fake, retries=0)
    except SystemExit as e:
        assert "--resume" in str(e) and "1/3" in str(e)
    else:
        raise AssertionError("expected the run to stop with shards incomplete")
    assert not os.path.exists(tmp_path / "sim.txt"), "no merged file from incomplete shards"
    fake2 = FakeSim()
    lines = run(tmp_path, monkeypatch, fake2, resume_run=True)
    assert len(lines) == 6
    assert [r for _, r in fake2.calls] == [True, True]
    assert lines[0] == "result cases.txt.0 0", "the line written before the stop is kept"


def test_resume_skips_finished_shards_and_restarts_when_the_cases_changed(tmp_path, monkeypatch):
    run(tmp_path, monkeypatch, FakeSim())
    fake = FakeSim()
    run(tmp_path, monkeypatch, fake, resume_run=True)
    assert fake.calls == [], "everything was done: no simulator started"
    fake = FakeSim()
    lines = run(tmp_path, monkeypatch, fake, jobs=3, resume_run=True)  # other shard layout
    assert len(fake.calls) == 3 and len(lines) == 6, "old outputs discarded, all shards rerun"


def test_plus_cases_prepends_plus_line(tmp_path):
    src = tmp_path / "cases.txt"
    src.write_text("scr 1 2\n0000 1\n")
    out = cd.plus_cases(str(src), str(tmp_path / "cases_plus.txt"))
    assert open(out).read() == "plus\nscr 1 2\n0000 1\n"
