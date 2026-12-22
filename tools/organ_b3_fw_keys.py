#!/usr/bin/env python3
"""Per-footage key-down weights of the B3 model (model 0) for the firmware processor `0x121E2B`.

`docs/research/b3-stage-fw.md`. `organ_bass_state.py capture --model 0 --drawbars D` records, for
every key 24..108, the increments the ARM key-down adds to the window words `DM 0x951F1 + k`
(window 1, the drawbar item) and `DM 0x95241 + k` (window 2, the percussion item) and the step of
the gain word `S` (`DM 0xB44C9 = phi(S)`). One run per drawbar at level 8 (`800000000` ..
`000000008`) separates the nine footages; `build` merges them into one derived table:

    python tools/organ_b3_fw_keys.py build OUT.csv b3-state-800000000.csv ... b3-state-000000008.csv

Table rows: `key,footage,window,index,delta_bits`; footage `0..8` for the drawbar item (window 0
and 1 rows), footage `9` for the percussion item (window 2 rows, identical in every run).
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

FOOTAGES = 9
PERC = 9
PERC_THIRD = 10
NL = chr(10)


def footage_of(drawbars: str) -> int:
    """Index of the one non zero drawbar of a single footage setting such as `008000000`."""
    nz = [i for i, c in enumerate(drawbars) if c != "0"]
    if len(nz) != 1 or len(drawbars) != FOOTAGES:
        raise ValueError(f"not a single footage setting: {drawbars!r}")
    return nz[0]


def read_state(text: str) -> list[tuple[int, int, int, str]]:
    """`(key, window, index, delta_bits)` rows of an `organ_bass_state.py` CSV."""
    rows = []
    for line in text.splitlines()[1:]:
        key, win, idx, bits = line.split(",")
        rows.append((int(key), int(win), int(idx), bits))
    return rows


def merge(runs: dict[int, list[tuple[int, int, int, str]]]) -> list[str]:
    """Table lines of the single footage runs `{footage: rows}` (window 2 taken once, checked)."""
    if sorted(runs) != list(range(FOOTAGES)):
        raise ValueError(f"need the nine footages, got {sorted(runs)}")
    perc = {(k, i, b) for k, w, i, b in runs[0] if w == 2}
    for j, rows in runs.items():
        if {(k, i, b) for k, w, i, b in rows if w == 2} != perc:
            raise ValueError(f"window 2 of footage {j} differs from footage 0")
    out = ["key,footage,window,index,delta_bits"]
    for j in range(FOOTAGES):
        out += [f"{k},{j},{w},{i},{b}" for k, w, i, b in sorted(runs[j]) if w in (0, 1)]
    out += [f"{k},{PERC},2,{i},{b}" for k, i, b in sorted(perc)]
    return out


def third_rows(rows: list[tuple[int, int, int, str]]) -> list[str]:
    """Footage 10 table lines: the window 2 rows of a `--harmonic 1` run."""
    return [f"{k},{PERC_THIRD},2,{i},{b}" for k, w, i, b in sorted(rows) if w == 2]


def cmd_build(a: argparse.Namespace) -> int:
    runs = {}
    for path in a.runs:
        runs[footage_of(path.stem.rsplit("-", 1)[-1])] = read_state(path.read_text())
    lines = merge(runs)
    if a.third:
        lines += third_rows(read_state(a.third.read_text()))
    a.out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{sum(len(r) for r in runs.values())} rows -> {a.out}")
    return 0


def hann_peaks(x, fs: float, count: int = 8) -> list[tuple[float, float]]:  # noqa: ANN001
    """`(hz, amplitude)` of the strongest Hann window peaks of `x` (amplitude = `2 |X| / sum w`)."""
    import numpy as np

    n = len(x)
    win = np.hanning(n + 1)[:n]
    spec = 2 * np.abs(np.fft.rfft(np.asarray(x) * win)) / win.sum()
    peak = [k for k in range(2, len(spec) - 1) if spec[k - 1] < spec[k] >= spec[k + 1]]
    peak = sorted(peak, key=lambda k: -spec[k])
    keep = [k for k in peak if spec[k] > 1e-3 * spec[peak[0]]][:count]
    return [(k * fs / n, float(spec[k])) for k in sorted(keep)]


def cmd_lines(a: argparse.Namespace) -> int:  # pragma: no cover - runs the oracle
    """Strongest lines (8192 points after 1,200 samples at the DSP rate) of every case."""
    import tempfile

    import organ_proc_oracle as po
    import organ_replay as rp

    boot = po.strip_sentinels(a.boot.read_text().splitlines())
    lines = ["case,hz,out_amp"]
    for spec in a.cases:
        name, path = spec.split("=")
        body = po.strip_sentinels(Path(path).read_text().splitlines())
        with tempfile.TemporaryDirectory() as t:
            script = Path(t) / "case.script"
            script.write_text(NL.join(boot + body) + NL, encoding="utf-8")
            ns = argparse.Namespace(
                image=a.image, script=str(script), exe=a.exe, dump=None, window=None
            )
            ns.gen = "0x121bbe:0x121e28:I0=0xc00f2,I1=0xb52c7"
            ns.proc = "0x121e2b:0x122293:I0=0xc00ea,I1=0xb472c"
            calls = (1200 + 8192) // 2
            want, _mem = rp.oracle_calls(ns, calls)
        raw = want.view("<f4") if want.dtype != "<f4" else want
        x = [v for r in raw.tolist() for v in (r[0], r[2])][1200 : 1200 + 8192]
        lines += [f"{name},{hz:.2f},{amp:.6g}" for hz, amp in hann_peaks(x, a.fs)]
    a.out.write_text(NL.join(lines) + NL, encoding="utf-8", newline=NL)
    print(f"{len(lines) - 1} lines -> {a.out}")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build")
    b.add_argument("out", type=Path)
    b.add_argument("runs", type=Path, nargs="+")
    b.add_argument("--third", type=Path, help="state CSV of a `--harmonic 1` run (footage 10)")
    ln = sub.add_parser("lines")
    ln.add_argument("image")
    ln.add_argument("boot", type=Path)
    ln.add_argument("out", type=Path)
    ln.add_argument("cases", nargs="+", help="NAME=SCRIPT")
    ln.add_argument("--exe", default="sharc-chain")
    ln.add_argument("--fs", type=float, default=43_402.6)
    a = ap.parse_args(argv)
    return {"build": cmd_build, "lines": cmd_lines}[a.cmd](a)


if __name__ == "__main__":
    sys.exit(main())
