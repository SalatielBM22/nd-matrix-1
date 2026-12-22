"""Combiner of audio events, key-edge proposals and fingertip distance, leave-one-video-out.

Candidates are the union of the three note sources, merged by pitch and onset. A logistic
regression (L2) scores each candidate; it and its decision threshold are fitted on the other videos
only, then applied to the left-out one.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any

import key_ds
import key_ds_score
import key_truth
import numpy as np

MERGE_S = 0.15  # ASSUMED: onsets this close on one pitch are one note
TIP_PAD_S = 0.15  # ASSUMED: fingertip frames around the onset
CROWD_S = 0.05  # ASSUMED: key-edge proposals this close count as simultaneous (shadows, flashes)
LAG_TOL_S = 0.25  # ASSUMED: match window used to measure a source's onset lag on training videos
L2 = 1.0  # ASSUMED: ridge penalty on standardized features
NEWTON_STEPS = 25
P_DECIMALS = 9  # ASSUMED: far below any real difference, far above float noise between machines

SOURCES = ("transkun", "audio", "edge")
FEATURES = (
    "transkun",
    "velocity",
    "audio",
    "audio_rank",
    "edge",
    "edge_ratio",
    "edge_skin",
    "edge_crowd",
    "black",
    "tip_exact",
    "tip_near",
    "tip_distance",
)
FEATURE_SETS = {
    "all": FEATURES,
    "no_edge": tuple(f for f in FEATURES if not f.startswith("edge")),
    "picture_only": ("edge", "edge_ratio", "edge_skin", "edge_crowd", "black", "tip_exact",
                     "tip_near", "tip_distance"),
}  # fmt: skip


@dataclass(frozen=True)
class Sources:
    """Note sources and fingertip frames of one window."""

    window: key_ds.DsWindow
    transkun: Sequence[dict[str, Any]]
    audio: Sequence[dict[str, Any]]
    edge: Sequence[dict[str, Any]]
    times: Sequence[float]
    cands: Sequence[set[int]]


def merge(src: Sources, use: Sequence[str]) -> list[dict[str, Any]]:
    """One candidate per note: ``{midi, <source>: event}`` for each source that reports it."""
    out: list[dict[str, Any]] = []
    for name in SOURCES:
        if name not in use:
            continue
        for e in sorted(getattr(src, name), key=lambda e: e["onset_s"]):
            near = [
                c
                for c in out
                if c["midi"] == e["midi"]
                and name not in c
                and abs(c["anchor"] - e["onset_s"]) <= MERGE_S
            ]
            if near:
                min(near, key=lambda c: abs(c["anchor"] - e["onset_s"]))[name] = e
            else:
                out.append({"midi": e["midi"], "anchor": e["onset_s"], name: e})
    return out


def onset_of(candidate: dict[str, Any], lags: dict[str, float]) -> float:
    """Key-edge onset when present (frame accurate), else an audio onset minus its usual lag."""
    for name in ("edge", "transkun", "audio"):
        if name in candidate:
            return candidate[name]["onset_s"] - lags.get(name, 0.0)
    raise ValueError("candidate without a source")


def lag(windows: Sequence[Sources], name: str) -> float:
    """Median onset lag of one source behind the truth on ``windows``."""
    errs: list[float] = []
    for s in windows:
        events = list(getattr(s, name))
        for ti, ei in key_truth.match_notes(s.window.truth.notes, events, 0, LAG_TOL_S):
            errs.append(events[ei]["onset_s"] - s.window.truth.notes[ti].onset_s)
    return float(np.median(errs)) if errs else 0.0


def tip_features(src: Sources, midi: int, onset_s: float) -> tuple[float, float, float]:
    """Share of frames with a tip on the key and within one key, and the closest tip (0..1)."""
    frames = [c for t, c in zip(src.times, src.cands, strict=True) if abs(t - onset_s) <= TIP_PAD_S]
    if not frames:
        return 0.0, 0.0, 1.0
    exact = sum(midi in c for c in frames) / len(frames)
    near = sum(any(abs(m - midi) <= 1 for m in c) for c in frames) / len(frames)
    dist = min((abs(m - midi) for c in frames for m in c), default=4)
    return exact, near, min(dist, 4) / 4


def candidates(src: Sources, use: Sequence[str], lags: dict[str, float]) -> list[dict[str, Any]]:
    """Merged candidates with onset and feature vector."""
    strengths = sorted(e["strength"] for e in src.audio)
    out = []
    for c in merge(src, use):
        onset = onset_of(c, lags)
        tk, au, ed = c.get("transkun"), c.get("audio"), c.get("edge")
        rank = np.searchsorted(strengths, au["strength"], "right") / len(strengths) if au else 0.0
        exact, near, dist = tip_features(src, c["midi"], onset)
        crowd = sum(abs(e["onset_s"] - onset) <= CROWD_S for e in src.edge) if ed else 0
        values = {
            "transkun": float(tk is not None),
            "velocity": tk["velocity"] / 127 if tk else 0.0,
            "audio": float(au is not None),
            "audio_rank": float(rank),
            "edge": float(ed is not None),
            "edge_ratio": float(np.log1p(ed["ratio"])) if ed else 0.0,
            "edge_skin": ed["skin"] if ed else 0.0,
            "edge_crowd": float(np.log1p(crowd)),
            "black": float(c["midi"] % 12 in (1, 3, 6, 8, 10)),
            "tip_exact": exact,
            "tip_near": near,
            "tip_distance": dist,
        }
        out.append({"midi": c["midi"], "onset_s": round(float(onset), 3), "features": values})
    return out


def labels(window: key_ds.DsWindow, cands: Sequence[dict[str, Any]]) -> list[tuple[dict, bool]]:
    """Candidates the scorer would count, each with whether it matches a truth note exactly."""
    kept, pairs = key_ds_score.scored_events(window, cands, 0)
    hit = {ei for _ti, ei in pairs}
    return [(c, i in hit) for i, c in enumerate(kept)]


def fit(x: np.ndarray, y: np.ndarray, l2: float = L2) -> np.ndarray:
    """Ridge logistic regression by Newton steps; ``x`` has a leading column of ones."""
    w = np.zeros(x.shape[1])
    penalty = np.full(x.shape[1], l2)
    penalty[0] = 0.0
    for _ in range(NEWTON_STEPS):
        p = 1.0 / (1.0 + np.exp(-np.clip(x @ w, -30, 30)))
        grad = x.T @ (p - y) + penalty * w
        hess = (x * (p * (1 - p))[:, None]).T @ x + np.diag(penalty + 1e-6)
        w = w - np.linalg.solve(hess, grad)
    return w


@dataclass(frozen=True)
class Model:
    names: tuple[str, ...]
    mean: np.ndarray
    scale: np.ndarray
    weights: np.ndarray
    threshold: float
    lags: dict[str, float]

    def probability(self, cands: Sequence[dict[str, Any]]) -> np.ndarray:
        if not cands:
            return np.zeros(0)
        x = np.array([[c["features"][n] for n in self.names] for c in cands], dtype=np.float64)
        x = np.column_stack([np.ones(len(x)), (x - self.mean) / self.scale])
        p = 1.0 / (1.0 + np.exp(-np.clip(x @ self.weights, -30, 30)))
        return np.round(p, P_DECIMALS)  # equal candidates stay tied on every machine


def best_threshold(p: np.ndarray, y: np.ndarray, truth: int) -> float:
    """Probability cut with the best F1 (``truth`` includes notes no candidate reaches)."""
    order = np.argsort(-p, kind="stable")
    ranked, tp = p[order], np.cumsum(y[order])
    ends = np.flatnonzero(np.append(ranked[:-1] != ranked[1:], True))  # tied items pass together
    f = 2 * tp[ends] / (ends + 1 + truth)
    return float(ranked[ends[int(np.argmax(f))]])


def train(windows: Sequence[Sources], use: Sequence[str], names: Sequence[str]) -> Model:
    lags = {n: lag(windows, n) for n in ("transkun", "audio") if n in use}
    rows: list[tuple[dict, bool]] = []
    for s in windows:
        rows += labels(s.window, candidates(s, use, lags))
    x = np.array([[c["features"][n] for n in names] for c, _ in rows], dtype=np.float64)
    y = np.array([hit for _, hit in rows], dtype=np.float64)
    mean, scale = x.mean(axis=0), x.std(axis=0)
    scale[scale == 0] = 1.0
    xs = np.column_stack([np.ones(len(x)), (x - mean) / scale])
    model = Model(tuple(names), mean, scale, fit(xs, y), 0.5, lags)
    truth = sum(len(s.window.truth.notes) for s in windows)
    cut = best_threshold(model.probability([c for c, _ in rows]), y, truth)
    return Model(model.names, mean, scale, model.weights, cut, lags)


def apply(model: Model, src: Sources, use: Sequence[str]) -> list[dict[str, Any]]:
    """Candidates of one window with ``probability`` and ``confirmed``."""
    cands = candidates(src, use, model.lags)
    for c, p in zip(cands, model.probability(cands), strict=True):
        c["probability"] = round(float(p), 4)
        c["confirmed"] = bool(p >= model.threshold)
    return cands


def sources_for(feature_set: str) -> tuple[str, ...]:
    return ("edge",) if feature_set == "picture_only" else SOURCES


def leave_one_video_out(
    windows: Sequence[Sources], feature_set: str = "all"
) -> tuple[dict[str, list[dict[str, Any]]], dict[str, Model]]:
    """Events per window id, each produced by the model trained without that window's video."""
    names, use = FEATURE_SETS[feature_set], sources_for(feature_set)
    events: dict[str, list[dict[str, Any]]] = {}
    models: dict[str, Model] = {}
    for video in sorted({s.window.video for s in windows}):
        model = train([s for s in windows if s.window.video != video], use, names)
        models[video] = model
        for s in windows:
            if s.window.video == video:
                events[s.window.id] = apply(model, s, use)
    return events, models
