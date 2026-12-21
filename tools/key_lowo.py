#!/usr/bin/env python3
"""Leave-one-window-out evaluation of the key-state confirmation rules, from committed data only.

    uv run python -I tools/key_lowo.py                        # print the table
    uv run python -I tools/key_lowo.py --json out.json        # also write every fold
    uv run python -I tools/key_lowo.py --extra-truth more.json --data-dir dir/

For each window, the rule of a family is chosen on the other windows (best F1 at +-1 semitone of
the confirmed events; ties go to the rule closest to the shipped one) and scored on that window.
The fingertip source is the committed MediaPipe landmarks (``key_hands/``). The geometry presets
and the choice of that source were made on all committed windows and are NOT held out.

``--extra-truth`` adds windows from another truth file: they are scored with the rule chosen on
the committed windows (``external``) and join a second leave-one-out run (``pooled_with_extra``).
Their ``<id>_audio.json`` and ``<id>_hands.json`` are read from ``--data-dir`` (flat folder) or
from ``docs/research/data/key_audio`` and ``key_hands``.
"""

from __future__ import annotations

import argparse
import itertools
import json
import sys
from collections.abc import Sequence
from dataclasses import asdict, astuple, dataclass, fields
from functools import lru_cache
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import audio_notes  # noqa: E402
import key_hands  # noqa: E402
import key_rules  # noqa: E402
import key_truth  # noqa: E402
import key_vision  # noqa: E402
from key_rules import DEFAULT, Config  # noqa: E402

COMMITTED = Path(__file__).resolve().parents[1] / "docs" / "research" / "data"

# ASSUMED grids, fixed before the held-out numbers were computed.
THRESHOLDS = tuple(round(0.05 * i, 2) for i in range(1, 20))
PADS = (0.1, 0.2, 0.3, 0.4)
NEIGHBORS = (1.0, 0.5, 0.0)
AUDIO_MIXES = ((0.25, False), (0.5, False), (0.75, False), (0.0, True))  # (weight, product)


def _grid(pads=(0.3,), neighbors=(1.0,), tapers=(False,), mixes=((0.0, False),)) -> list[Config]:
    return [
        Config(p, n, t, w, prod, th)
        for p, n, t, (w, prod), th in itertools.product(pads, neighbors, tapers, mixes, THRESHOLDS)
    ]


def _ordered(grid: Sequence[Config]) -> tuple[Config, ...]:
    """Closest to the shipped rule first, so that ``max`` breaks ties toward it."""

    def key(c: Config):
        changed = sum(
            getattr(c, f.name) != getattr(DEFAULT, f.name)
            for f in fields(c)
            if f.name != "threshold"
        )
        return changed, round(abs(c.threshold - DEFAULT.threshold), 3), astuple(c)

    return tuple(sorted(grid, key=key))


FAMILIES: dict[str, tuple[Config, ...]] = {
    "fixed": (DEFAULT,),
    "threshold": _ordered(_grid()),
    "video_weighted": _ordered(_grid(PADS, NEIGHBORS, (False, True))),
    "audio_mix": _ordered(_grid(mixes=AUDIO_MIXES)),
    "all": _ordered(_grid(PADS, NEIGHBORS, (False, True), ((0.0, False), *AUDIO_MIXES))),
}


@dataclass(frozen=True, eq=False)
class WindowData:
    """A truth window with its audio events and fingertip candidate keys per frame."""

    window: key_truth.TruthWindow
    events: Sequence[audio_notes.NoteEvent]
    times: Sequence[float]
    cands: Sequence[set[int]]


def load_window(window: key_truth.TruthWindow, data_dirs: Sequence[Path] = ()) -> WindowData:
    def read(kind: str) -> Any:
        name = f"{window.id}_{kind}.json"
        for p in [*(Path(d) / name for d in data_dirs), COMMITTED / f"key_{kind}" / name]:
            if p.is_file():
                return json.loads(p.read_text(encoding="utf-8"))
        raise FileNotFoundError(f"{name}: not in --data-dir or docs/research/data/key_{kind}")

    events = [audio_notes.NoteEvent(**e) for e in read("audio")]
    times, cands = key_hands.dump_candidates(read("hands"), key_vision.GEOMETRIES[window.geometry])
    return WindowData(window, events, times, cands)


def load_extra(path: Path, known_ids: set[str]) -> list[key_truth.TruthWindow]:
    windows = key_truth.load_truth(path)
    for w in windows:
        if w.id in known_ids:
            raise ValueError(f"{path}: window id {w.id!r} is already in the committed truth")
    return windows


@lru_cache(maxsize=None)
def _video(data: WindowData, pad_s: float, neighbor: float, taper: bool) -> tuple[float, ...]:
    return tuple(
        key_rules.weighted_support(data.events, data.times, data.cands, pad_s, neighbor, taper)
    )


@lru_cache(maxsize=None)
def score(data: WindowData, config: Config) -> dict[str, Any]:
    video = _video(data, config.pad_s, config.neighbor, config.taper)
    ok = key_rules.confirm(config, video, key_rules.strength_rank(data.events))
    rows = [{**e.to_dict(), "confirmed": c} for e, c in zip(data.events, ok, strict=True)]
    return key_truth.score_window(data.window, rows)


def _f1(scores: Sequence[dict[str, Any]]) -> float:
    tp = sum(s["confirmed_tol1"]["tp"] for s in scores)
    events = sum(s["confirmed_tol1"]["events"] for s in scores)
    truth = sum(s["confirmed_tol1"]["truth"] for s in scores)
    return 2 * tp / (events + truth) if events + truth else 0.0


def select(train: Sequence[WindowData], grid: Sequence[Config]) -> Config:
    return max(grid, key=lambda c: _f1([score(d, c) for d in train]))


def _summary(scores: Sequence[dict[str, Any]], kind: str = "confirmed") -> dict[str, Any]:
    agg = key_truth.aggregate(scores)
    keys = ("events", "tp", "precision", "precision_ci95", "recall", "recall_ci95")
    out: dict[str, Any] = {"windows": agg["windows"], "n_truth": agg["n_truth"]}
    for tol in key_truth.TOLERANCES:
        out[f"{kind}_tol{tol}"] = {k: agg[f"{kind}_tol{tol}"][k] for k in keys}
    return out


def leave_one_out(data: Sequence[WindowData], grid: Sequence[Config]) -> dict[str, Any]:
    if len(data) < 2:
        raise ValueError("leave-one-window-out needs at least 2 windows")
    folds, held = [], []
    for i, test in enumerate(data):
        config = select([d for j, d in enumerate(data) if j != i], grid)
        held.append(score(test, config))
        folds.append(
            {"window": test.window.id, "config": asdict(config), "held_out": _summary([held[-1]])}
        )
    return {"folds": folds, "pooled": _summary(held)}


def report(data: Sequence[WindowData], extra: Sequence[WindowData] = ()) -> dict[str, Any]:
    out: dict[str, Any] = {
        "selection": "max F1 at +-1 semitone on the training windows, ties to the shipped rule",
        "windows": [d.window.id for d in data],
        "extra_windows": [d.window.id for d in extra],
        "audio_only": _summary([score(d, DEFAULT) for d in [*data, *extra]], "audio"),
        "families": {},
    }
    for name, grid in FAMILIES.items():
        config = select(data, grid)
        entry: dict[str, Any] = {
            "grid_size": len(grid),
            "in_sample": {"config": asdict(config), **_summary([score(d, config) for d in data])},
            **leave_one_out(data, grid),
        }
        if extra:
            entry["external"] = _summary([score(d, config) for d in extra])
            entry["pooled_with_extra"] = leave_one_out([*data, *extra], grid)
        out["families"][name] = entry
    return out


def _cell(r: dict[str, Any]) -> str:
    def ci(x):
        return "-" if x is None else f"{x[0]:.3f}..{x[1]:.3f}"

    return (
        f"P {r['tp']}/{r['events']}={r['precision']} [{ci(r['precision_ci95'])}] "
        f"R={r['recall']} [{ci(r['recall_ci95'])}]"
    )


def format_report(rep: dict[str, Any]) -> str:
    lines = [f"windows: {', '.join(rep['windows'])}; {rep['selection']}"]
    for name, entry in rep["families"].items():
        lines.append(f"{name} ({entry['grid_size']} rules)")
        rows = [("in-sample", entry["in_sample"]), ("held-out", entry["pooled"])]
        rows += [(f"  {f['window']}", f["held_out"]) for f in entry["folds"]]
        if "external" in entry:
            rows += [("external", entry["external"])]
            rows += [("held-out+extra", entry["pooled_with_extra"]["pooled"])]
        for label, r in rows:
            for tol in key_truth.TOLERANCES:
                lines.append(
                    f"  {label:<18} n={r['n_truth']:<3} tol{tol} {_cell(r[f'confirmed_tol{tol}'])}"
                )
    return "\n".join(lines)


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--truth", type=Path, default=key_truth.DEFAULT_TRUTH)
    ap.add_argument("--extra-truth", type=Path)
    ap.add_argument("--data-dir", type=Path, action="append", default=[])
    ap.add_argument("--json", type=Path)
    args = ap.parse_args(argv)
    windows = key_truth.load_truth(args.truth)
    data = [load_window(w, args.data_dir) for w in windows]
    extra = []
    if args.extra_truth:
        for w in load_extra(args.extra_truth, {w.id for w in windows}):
            extra.append(load_window(w, args.data_dir))
    rep = report(data, extra)
    print(format_report(rep))
    if args.json:
        args.json.write_text(json.dumps(rep, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
