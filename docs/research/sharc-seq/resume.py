"""Resume bookkeeping for the simulator batches (`sim_batch.py`, `census_diff.py`).

`sim_batch.py` writes exactly one line per case (a result line or a `HALT ...` line), flushed after
each case, so the number of complete lines in its output file is the number of cases already done.
A crash can leave a last line half written; `resume_point` cuts it off. No simulator needed here.
"""
import os


def complete_lines(path, trim=False):
    """Number of newline-terminated lines in `path` (0 when it does not exist). With `trim`, a
    trailing partial line is removed from the file so appending starts on a clean line."""
    try:
        data = open(path, 'rb').read()
    except FileNotFoundError:
        return 0
    end = data.rfind(b'\n') + 1
    if trim and end != len(data):
        with open(path, 'r+b') as f:
            f.truncate(end)
    return data[:end].count(b'\n')


def resume_point(path):
    """Index of the first case still to run: the complete lines of `path`, partial line trimmed."""
    return complete_lines(path, trim=True)


def shard_complete(out_path, n_cases):
    """True when the shard's output already holds a line for each of its `n_cases` cases."""
    return complete_lines(out_path) >= n_cases


def same_cases(path, text):
    """True when the shard's case file on disk is exactly `text` (so its output lines still match
    the cases about to run). A shard whose cases changed (other --jobs, --seed, --sample) must start over."""
    try:
        return open(path).read() == text
    except FileNotFoundError:
        return False


def discard(path):
    """Removes a stale shard output."""
    if os.path.exists(path):
        os.remove(path)
