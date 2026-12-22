#!/usr/bin/env python3
"""Measure the key detectors on the DSoundman truth windows.

    uv run python -I tools/key_ds_eval.py extract --transkun zhdWGoWux1w=events.json  # needs clips
    uv run python -I tools/key_ds_eval.py report --json out.json     # committed derived data only

``extract`` writes the audio events (``audio_notes`` and a Transkun stream), the key-edge
proposals, the shipped skin-mask rule and the white-key front correction per window into
``docs/research/data/key_ds/``; the fingertip landmarks come from ``key_ds.py dump``. Transkun
streams default to ``piano_events_<video>.json``.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from dataclasses import replace
from functools import partial
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` drops the script dir

import key_calibrate  # noqa: E402
import key_combine  # noqa: E402
import key_ds  # noqa: E402
import key_ds_score  # noqa: E402
import key_edge  # noqa: E402
import key_eval  # noqa: E402
import key_frames  # noqa: E402
import key_hands  # noqa: E402
import key_support  # noqa: E402
import key_truth  # noqa: E402
import key_vision  # noqa: E402
import video_ref  # noqa: E402

TOLERANCES = (0, 1)
STREAM_PAD_S = 0.5
TRANSKUN_LAG_S = 0.06  # EMPIRICAL: 52..70 ms behind the video key-down (piano-transcription.md)
CHECK_TOL_S = 0.15  # ASSUMED: looser than the score, the audio onset is only roughly timed
PRESET = "ha88_overhead"  # the shipped HA88 preset, measured on another video (z0UQuhlwkWI)


def slice_stream(path: Path, start_s: float, end_s: float) -> list[dict[str, Any]]:
    """Events of a transcriber stream with an onset in ``[start_s, end_s]``."""
    events = json.loads(Path(path).read_text(encoding="utf-8"))["events"]
    keep = ("midi", "onset_s", "offset_s", "velocity")
    return [{k: round(e[k], 3) for k in keep} for e in events if start_s <= e["onset_s"] <= end_s]


def front_fit(window: key_ds.DsWindow, ref: Any) -> dict[str, Any]:
    """White-key boundaries at the key front against the black-key fit (``key_calibrate``)."""
    h, w = ref.shape
    g = window.geometry
    band = (0, int(g.black_bottom * h))
    ra = key_calibrate.front_rows(band, h, 0.08, 0.40)
    rb = key_calibrate.front_rows(band, h, 0.55, 0.88)
    fa, fb = (key_calibrate.fit_front_gaps(ref, r, g.c_left * w, g.wk * w) for r in (ra, rb))
    out: dict[str, Any] = {"front_affine": [1.0, 0.0], "front_warp": None, "rms_px": None}
    if fa is not None and fb is not None:
        ya, yb = (ra[0] + ra[1]) / 2 / h, (rb[0] + rb[1]) / 2 / h
        out["front_warp"] = [ya, fa[0], fa[1] / w, yb, fb[0], fb[1] / w]
        out["rms_px"] = round(max(fa[2], fb[2]), 2)
    else:
        rows = key_calibrate.front_rows(band, h, 0.08, 0.88)
        one = fa or fb or key_calibrate.fit_front_gaps(ref, rows, g.c_left * w, g.wk * w)
        if one is not None:
            out["front_affine"] = [one[0], one[1] / w]
            out["rms_px"] = round(one[2], 2)
    return out


def corrected(geo: key_vision.Geometry, fit: dict[str, Any]) -> key_vision.Geometry:
    warp = fit["front_warp"]
    return replace(
        geo,
        front_affine=tuple(fit["front_affine"]),
        front_warp=None if warp is None else tuple(warp),
    )


def shipped_events(ctx: key_eval.WindowContext, w: key_ds.DsWindow) -> dict[str, list]:
    """The shipped skin-mask rule (4 fps) with its default crop and keys, then with this video's."""
    ctx.geometry = w.geometry
    return {
        name: [e for e in key_eval.variant_baseline(ctx, legacy) if e["confirmed"]]
        for name, legacy in (("default", True), ("geometry", False))
    }


def extract(windows: Sequence[key_ds.DsWindow], streams: dict[str, Path], store: Path) -> None:
    for w in windows:
        ctx = key_eval.WindowContext(w.truth)
        if ctx.media is None:
            raise FileNotFoundError(f"{w.id}: no clip for {w.video}")
        start, duration = w.truth.clip()
        key_ds.write(w.id, "audio", [e.to_dict() for e in ctx.audio_events()], store)
        stream = streams.get(w.video, key_ds.DATA / f"piano_events_{w.video}.json")
        span = (w.truth.start_s - STREAM_PAD_S, w.truth.end_s + STREAM_PAD_S)
        key_ds.write(w.id, "transkun", slice_stream(stream, *span), store)
        band = tuple(y / w.frame[1] for y in w.rows["band"])
        times, rows, skin = key_edge.read_band(ctx.media, start, duration, band)
        key_ds.write(w.id, "edge", key_edge.propose(times, rows, skin, w.geometry), store)
        g = w.geometry
        frames = key_frames.iter_frames(ctx.media, start, duration, 2.0, g.crop)
        ref = key_calibrate.reference_luma([f for _t, f in frames])
        fit = front_fit(w, ref)
        auto = key_calibrate.calibrate(ref, "ha88", g.crop)
        fit["auto_calibration"] = None if auto is None else "ok"
        key_ds.write(w.id, "front", fit, store)
        key_ds.write(w.id, "skin", shipped_events(ctx, w), store)
        print(f"{w.id}: done", flush=True)


def fingertips(w: key_ds.DsWindow, geo: key_vision.Geometry, store: Path) -> tuple[list, list]:
    return key_hands.dump_candidates(key_ds.read(w.id, "hands", store), geo)


def confirm(
    events: Sequence[dict[str, Any]], times: Sequence[float], cands: Sequence[set[int]]
) -> list[dict[str, Any]]:
    """The shipped video rule on fingertip frames (``hands30``): onset +-0.3 s, support >= 0.30."""
    notes = [key_eval.audio_notes.NoteEvent(e["midi"], e["onset_s"], e["offset_s"], 0.0)
             for e in events]  # fmt: skip
    support = key_support.onset_support(notes, times, cands, key_eval.ONSET_PAD_S, tolerance=1)
    return [
        {**e, "confirmed": s >= video_ref.VIDEO_SUPPORT_MIN}
        for e, s in zip(events, support, strict=True)
    ]


def load_sources(w: key_ds.DsWindow, store: Path) -> key_combine.Sources:
    times, cands = fingertips(w, w.geometry, store)
    return key_combine.Sources(
        w,
        key_ds.read(w.id, "transkun", store),
        key_ds.read(w.id, "audio", store),
        key_ds.read(w.id, "edge", store),
        times,
        cands,
    )


def detector_events(
    sources: Sequence[key_combine.Sources], store: Path
) -> dict[str, dict[str, list[dict[str, Any]]]]:
    """Accepted events per detector name and window id."""
    names = (
        "audio",
        "shipped",
        "shipped_geo",
        "audio_hands",
        "audio_hands_preset",
        "transkun",
        "transkun_hands",
        "edge",
    )
    out: dict[str, dict[str, list[dict[str, Any]]]] = {n: {} for n in names}
    for s in sources:
        i = s.window.id
        out["audio"][i] = list(s.audio)
        skin = key_ds.read(i, "skin", store)
        out["shipped"][i], out["shipped_geo"][i] = skin["default"], skin["geometry"]
        out["audio_hands"][i] = [e for e in confirm(s.audio, s.times, s.cands) if e["confirmed"]]
        times, cands = fingertips(s.window, key_vision.GEOMETRIES[PRESET], store)
        out["audio_hands_preset"][i] = [e for e in confirm(s.audio, times, cands) if e["confirmed"]]
        out["transkun"][i] = list(s.transkun)
        out["transkun_hands"][i] = [
            e for e in confirm(s.transkun, s.times, s.cands) if e["confirmed"]
        ]
        out["edge"][i] = list(s.edge)
    for name in key_combine.FEATURE_SETS:
        events, _models = key_combine.leave_one_video_out(sources, name)
        out[f"combined_{name}"] = {i: [e for e in ev if e["confirmed"]] for i, ev in events.items()}
    return out


def causes(
    sources: Sequence[key_combine.Sources],
    kind: str,
    tolerance: int,
    store: Path,
    preset: bool = False,
) -> dict[str, dict[str, int]]:
    """``attribute_misses`` of the fingertip rule on ``kind`` events, summed per split.

    ``geometry_wrong`` compares the geometry in use with a better one: the shipped preset against
    the video's own keys (``preset``), else the video's black-key fit against its white-key front
    correction.
    """
    out: dict[str, dict[str, int]] = {}
    for s in sources:
        w = s.window
        if preset:
            times, cands = fingertips(w, key_vision.GEOMETRIES[PRESET], store)
            events = confirm(getattr(s, kind), times, cands)
            other = confirm(getattr(s, kind), s.times, s.cands)
        else:
            events = confirm(getattr(s, kind), s.times, s.cands)
            front = corrected(w.geometry, key_ds.read(w.id, "front", store))
            other = confirm(getattr(s, kind), *fingertips(w, front, store))
        row = key_ds_score.attribute_misses(w, events, other, tolerance)
        for split in ("all", w.split):
            total = out.setdefault(split, dict.fromkeys(row, 0))
            for k, v in row.items():
                total[k] += v
    return out


def audio_check(sources: Sequence[key_combine.Sources]) -> dict[str, dict[str, int]]:
    """How the labels and the key-edge cue compare with Transkun, which sees no picture.

    Transkun onsets are moved earlier by ``TRANSKUN_LAG_S``. ``unlabelled`` are its events that
    match no label (false notes or missed labels); ``unlabelled_edge`` those the edge cue reports.
    """
    out: dict[str, dict[str, int]] = {}
    for s in sources:
        w = s.window
        moved = [{**e, "onset_s": e["onset_s"] - TRANSKUN_LAG_S} for e in s.transkun]
        inside = [
            e
            for e in moved
            if w.truth.start_s <= e["onset_s"] <= w.truth.end_s
            and not any(b.holds(e["midi"], e["onset_s"]) for b in w.ignore)
        ]
        labelled = key_truth.match_notes(w.truth.notes, inside, 0, CHECK_TOL_S)
        heard = [key_truth.TruthNote(e["midi"], e["onset_s"]) for e in inside]
        seen = {i for i, _ in key_truth.match_notes(heard, list(s.edge), 0, CHECK_TOL_S)}
        used = {ei for _ti, ei in labelled}
        row = {
            "labels": len(w.truth.notes),
            "transkun": len(inside),
            "labels_heard": len(labelled),
            "heard_edge": len(seen),
            "unlabelled": len(inside) - len(used),
            "unlabelled_edge": len(seen - used),
        }
        total = out.setdefault(w.sound, dict.fromkeys(row, 0))
        for k, v in row.items():
            total[k] += v
    return out


def report(
    windows: Sequence[key_ds.DsWindow],
    store: Path = key_ds.STORE,
    train: Sequence[key_ds.DsWindow] = (),
) -> dict[str, Any]:
    """Scores and causes of ``windows``; ``train`` windows only add to the combiner's training."""
    sources = [load_sources(w, store) for w in windows]
    others = [load_sources(w, store) for w in train]
    groups = {
        "all": [w.id for w in windows],
        "dev": [w.id for w in windows if w.split == "dev"],
        "heldout": [w.id for w in windows if w.split == "heldout"],
        **{v: [w.id for w in windows if w.video == v] for v in sorted({w.video for w in windows})},
        **{s: [w.id for w in windows if w.sound == s] for s in sorted({w.sound for w in windows})},
    }
    by_id = {w.id: w for w in windows}
    detectors: dict[str, Any] = {}
    for name, events in detector_events([*others, *sources], store).items():
        for tol in TOLERANCES:
            rows = {i: key_ds_score.score_window(by_id[i], events[i], tol) for i in by_id}
            for group, ids in groups.items():
                if ids:
                    entry = detectors.setdefault(name, {}).setdefault(group, {})
                    entry[f"tol{tol}"] = key_ds_score.summarize([rows[i] for i in ids])
    return {
        "onset_tol_s": key_ds_score.ONSET_TOL_S,
        "windows": {
            w.id: {
                "video": w.video,
                "split": w.split,
                "sound": w.sound,
                "notes": len(w.truth.notes),
            }
            for w in windows
        },
        "detectors": detectors,
        "causes": {
            f"{kind}{'_preset' if preset else ''}_tol{tol}": causes(
                sources, kind, tol, store, preset
            )
            for kind in ("audio", "transkun")
            for preset in (False, True)
            for tol in TOLERANCES
        },
        "picture_free_check": audio_check(sources),
        "front_fit": {w.id: key_ds.read(w.id, "front", store) for w in windows},
    }


def format_report(rep: dict[str, Any], groups: Sequence[str] = ("all", "dev", "heldout")) -> str:
    lines = ["detector               group    tol  events   tp  truth  prec   recall  f1   f1_ci95"]
    for name, by_group in rep["detectors"].items():
        for group in groups:
            for tol in TOLERANCES:
                if group not in by_group:
                    continue
                r = by_group[group][f"tol{tol}"]
                lines.append(
                    f"{name:<22} {group:<8} {tol:>3}  {r['events']:>6} {r['tp']:>4} "
                    f"{r['truth']:>6}  {r['precision']!s:<6} {r['recall']!s:<6}  {r['f1']!s:<5}"
                    f"{r['f1_ci95']}"
                )
    for key, by_split in rep["causes"].items():
        lines.append(f"causes {key}: {by_split}")
    for sound, row in rep["picture_free_check"].items():
        lines.append(f"audio check {sound}: {row}")
    return "\n".join(lines)


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("command", choices=["extract", "report"])
    ap.add_argument("--transkun", nargs="*", default=[], metavar="VIDEO=FILE")
    ap.add_argument("--store", type=Path, default=key_ds.STORE)
    ap.add_argument("--json", type=Path)
    args = ap.parse_args(argv)
    windows = key_ds.load_windows()
    if args.command == "extract":
        streams = {v: Path(p) for v, p in map(partial(str.split, sep="=", maxsplit=1),
                                                args.transkun)}  # fmt: skip
        extract(windows, streams, args.store)
        return 0
    rep = report(windows, args.store)
    print(format_report(rep))
    if args.json:
        args.json.write_text(json.dumps(rep, indent=1) + "\n", encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
