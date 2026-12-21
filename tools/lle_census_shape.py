"""Shape metrics of one census row (split out of `lle_program_census.py`): release decay and
worst band, both LLE minus native."""

from __future__ import annotations


def decay_delta_db(rep: dict) -> float | None:
    """Release shape: (core last block - first block) minus the same for the LLE, dB."""
    rel = rep.get("release") if rep else None
    if not rel or not rel.get("core") or not rel.get("lle"):
        return None
    cb, lb = rel["core"]["blocks_db"], rel["lle"]["blocks_db"]
    return (cb[-1] - cb[0]) - (lb[-1] - lb[0])


#: A band counts toward the worst band delta only when the louder side is above this level, dB
#: (ASSUMED convention: below it both renders are at the noise floor of the capture).
BAND_FLOOR_DB = -80.0


def worst_band(rep: dict) -> tuple[str | None, float | None]:
    """Band with the largest |LLE minus native| among bands whose louder side is audible."""
    best: tuple[str | None, float | None] = (None, None)
    for name, b in (rep.get("bands_db") or {}).items():
        if max(b["core"], b["lle"]) < BAND_FLOOR_DB:
            continue
        d = float(b["lle"] - b["core"])
        if best[1] is None or abs(d) > abs(best[1]):
            best = (name, d)
    return best
