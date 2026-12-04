"""Drawbar sweep: level of each drawbar's line in the core render and in the LLE capture.

One program per drawbar (that bar at 8, the other eight at 0, percussion off; made with
`ns4 store-program --drawbars ... --percussion off`) is rendered by the core (`coreK.wav`) and by
the LLE (`lle_golden --wav`, host `.../pno-key_12000.wav`, lane `..._pno1.wav`). For note 60 the
bar K sounds the line `NOTE_HZ * RATIO[K]`. The tool reads the held part of each file (from
the onset plus 60 ms to the key-off), takes the level of the strongest bin within 3 % of that line,
and prints the line level in dBFS and in dB re the 16' bar of the same engine.
The firmware's own scale for positions is `arm_organ_weights.DRAWBAR_7BIT` (VERIFIED, see
`docs/research/organ-weights.md`); here every bar sits at position 8.

    python tools/drawbar_sweep_compare.py SWEEP_DIR   # dir with core0..8.wav, wav0..8/*.wav

Provenance: EMPIRICAL (measurement script). Footage ratios are exact: 16' 0.5, 5 1/3' 1.5,
8' 1, 4' 2, 2 2/3' 3, 2' 4, 1 3/5' 5, 1 1/3' 6, 1' 8 times the 8' pitch.
"""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from compare_core_lle import COMMON_RATE, LLE_RATE, db, onset_s, resample_fft, to_mono
from wav_stats import read_wav

#: Note 60 (8' pitch), Hz.
NOTE_HZ = 261.6256
#: Pitch of each drawbar relative to the 8' pitch, in drawbar order 16', 5 1/3', ... 1'.
RATIOS = (0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0)
NAMES = ("16'", "5 1/3'", "8'", "4'", "2 2/3'", "2'", "1 3/5'", "1 1/3'", "1'")
SKIP_S = 0.06
HELD_S = 0.20


def line_db(x: np.ndarray, hz: float, rate: int = COMMON_RATE) -> float:
    """Level in dB of the strongest bin within 3 % of `hz` in `x` (Hann window)."""
    w = np.hanning(len(x))
    p = np.abs(np.fft.rfft(x * w)) * 2 / w.sum()
    f = np.fft.rfftfreq(len(x), 1.0 / rate)
    sel = (f >= hz * 0.97) & (f <= hz * 1.03)
    return db(float(p[sel].max())) if sel.any() else -240.0


def held(x: np.ndarray, rate: int = COMMON_RATE) -> np.ndarray:
    """The part of `x` from onset + `SKIP_S`, `HELD_S` long (empty for silence)."""
    on = onset_s(x, rate)
    if on is None:
        return x[:0]
    i = int((on + SKIP_S) * rate)
    return x[i : i + int(HELD_S * rate)]


def load(path: Path, rate: float | None) -> np.ndarray:
    """Mono samples of a WAV at the common rate (`rate` = true rate of an LLE file)."""
    x, _ = read_wav(path.read_bytes())
    m = to_mono(x)
    return m if rate is None else resample_fft(m, rate)


def sweep(files: list[np.ndarray]) -> list[dict]:
    """Per drawbar: own line level, RMS, and the line re the 16' line of the same engine."""
    rows = []
    for k, x in enumerate(files):
        h = held(x)
        own = line_db(h, NOTE_HZ * RATIOS[k]) if len(h) else -240.0
        rms = db(float(np.sqrt((h**2).mean()))) if len(h) else -240.0
        rows.append({"bar": NAMES[k], "line_db": own, "rms_db": rms})
    base = rows[0]["line_db"]
    for r in rows:
        r["re_16_db"] = r["line_db"] - base
    return rows


def main(argv: list[str] | None = None) -> int:
    d = Path((argv or sys.argv[1:])[0])
    sets = {
        "core": [load(d / f"core{k}.wav", None) for k in range(9)],
        "lle lane": [load(d / f"wav{k}" / "pno-key_12000_pno1.wav", LLE_RATE) for k in range(9)],
        "lle host": [load(d / f"wav{k}" / "pno-key_12000.wav", LLE_RATE) for k in range(9)],
    }
    res = {n: sweep(f) for n, f in sets.items()}
    print(f"{'bar':8}" + "".join(f"{n:>26}" for n in res) + "   (line dBFS / re 16' dB)")
    for k in range(9):
        cells = "".join(
            f"{res[n][k]['line_db']:>14.1f}{res[n][k]['re_16_db']:>+11.1f}" for n in res
        )
        print(f"{NAMES[k]:8}{cells}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
