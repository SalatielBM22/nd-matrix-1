#!/usr/bin/env python3
"""Score the detectors of ``key_ds_eval`` on the held-out video (``key_truth_ds_heldout.json``).

    .reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_ds_heldout.py dump
    uv run python -I tools/key_ds_heldout.py extract      # needs the clip
    uv run python -I tools/key_ds_heldout.py report --json out.json

The truth of this video was committed before any detector or transcriber output of it was read, and
no threshold, feature or rule is changed for it. The combiner that scores it is trained on the
windows of ``key_truth_v2.json`` only (leave-one-video-out, and no held-out video is in that file).
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import key_ds  # noqa: E402
import key_ds_eval  # noqa: E402

TRUTH = key_ds.DATA / "key_truth_ds_heldout.json"
GEOMETRY = key_ds.DATA / "key_geometry_ds_heldout.json"


def load_windows() -> list[key_ds.DsWindow]:
    return key_ds.load_windows(TRUTH, GEOMETRY)


def training_windows(held: Sequence[key_ds.DsWindow]) -> list[key_ds.DsWindow]:
    """The development windows; fails if one of them shows a held-out video."""
    train = key_ds.load_windows()
    shared = {w.video for w in train} & {w.video for w in held}
    if shared:
        raise ValueError(f"held-out video in the training windows: {sorted(shared)}")
    return train


def report(store: Path = key_ds.STORE) -> dict[str, Any]:
    held = load_windows()
    return key_ds_eval.report(held, store, train=training_windows(held))


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=["dump", "extract", "report"])
    ap.add_argument("--store", type=Path, default=key_ds.STORE)
    ap.add_argument("--json", type=Path)
    args = ap.parse_args(argv)
    if args.command == "dump":
        key_ds.dump(load_windows(), store=args.store)
    elif args.command == "extract":
        key_ds_eval.extract(load_windows(), {}, args.store)
    else:
        rep = report(args.store)
        sounds = sorted({w["sound"] for w in rep["windows"].values()})
        print(key_ds_eval.format_report(rep, ("all", *sounds)))
        if args.json:
            args.json.write_text(json.dumps(rep, indent=1) + "\n", encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
