# `--mod-fx-laws`: health guard over the 384 factory programs and the proposal to flip it

- **Checked:** 2026-12-21
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (`.reference/`, 3,143,490,731 B), `program_sweep` (release, `crates/nord-tools`), `tools/synth_validation.json` (clip list only). Builds on [fx-mod2-types](fx-mod2-types.md), [audio-remaining](audio-remaining.md) row 6, D314. Numbers only.
- **Question:** do the Mod 1 / Mod 2 laws of D314 (RM 128-entry rate table, A-WAH `(v/256)^2`, SPIN floor and phase scaling, ENS delay scaling; opt-in `--mod-fx-laws`) pass the D22 / D136 health guard, and can the flip be proposed?

## 1. Run (VERIFIED, reproducible)

`program_sweep` renders every `.ns4p` of the factory bank (384 programs, notes C3 G3 E4 C5, velocity 100, 96,000 frames) in the engine defaults (`default`) and in `--firmware-all --firmware-routing` (`firmware`). It was run twice, in chunks of 40 programs (one process holds about 9 GB of caches; a single 384-program process was killed by the memory limit at program 92):

| Run | Flags |
|---|---|
| base | none |
| flags | `--mod-fx-laws --chorus-ext40 --pump-clock-law` (the three opt-ins of D314, D316, D365 together; the sweep flags are new in D365, `sweep_flags.rs`) |

```bash
cargo build --release -p nord-tools --bin program_sweep
B=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
for s in 0 40 80 120 160 200 240 280 320 360; do target/release/program_sweep "$B" --skip $s --limit 40 [FLAGS]; done
```

## 2. Result

| Check (mode `default`, 384 programs) | base | flags |
|---|---|---|
| programs with NaN or Inf | 0 | **0** |
| silent programs | 0 | **0** (no new silence) |
| programs with peak > 1.0 | 0 | **0** |
| programs clipped | 7 | 7 |
| programs with identical statistics | | 317 |
| rms change > 0.001 dB / > 0.01 dB / > 0.1 dB | | 17 / 13 / **4** |
| largest rms change | | 0.60 dB (`F/Time Warp Saw`); then 0.30 dB (`B/Roto EP Ondre J`), 0.19 dB (`F/Unclocked Pad`), 0.12 dB (`E/Spin Wurly II`) |
| largest peak change | | 0.050 (`F/Time Warp Saw`) |
| mean rms change | | +0.004 dB |

Mode `firmware`: the same, 0 NaN / Inf, 0 new silence, 0 peak > 1.0, 4 programs above 0.1 dB (largest 0.51 dB).

## 3. Not run here (and why)

- **17-clip `tools/synth_validate.py` mean** (11 Part A video clips and 6 Audible Genius lesson clips): the hardware media (`--video PartA.webm`, `--ag-dir`) are third-party recordings that are not in the repository and not in this cloud session; the tool cannot run without them. Local command: `uv run python tools/synth_validate.py run --video <PartA.webm> --backup <bank.ns4b> --workdir W --ag-dir <wavs> --variants legacy,<flags>` and `summary`. The Mod 1 / Mod 2 laws sit on the FX chain after the synth, so the synth clips (no FX) see them only through the layer FX of the clip's program.
- **Ranked program score** ([program-ranking](program-ranking.md), 384 programs against LLE captures): needs the per-program LLE captures (`target/bulk/`, hours of ARM + SHARC runs). Not run. The laws were verified against the oracle across all 0..=127 values (D314), which is a stronger statement than a ranked score per program.
- **Isolated run (2026-12-21, review follow-up):** `--mod-fx-laws` alone, same 384 programs, same chunks: 0 NaN / Inf, 0 new silence, 0 peak > 1.0, 4 programs above 0.1 dB, largest 0.60 dB (`F/Time Warp Saw`), mean +0.00376 dB, i.e. the same figures as the three flags together to the digits shown (`--chorus-ext40` and `--pump-clock-law` move no program in the `default` statistics). The proposal flips only `mod_fx_laws`, so this is the run that applies to it.

## Implications

- The health guard passes with margin: no NaN / Inf, no new silence, no new peak above 1.0, and 317 of 384 programs render with identical statistics.
- D367 proposes flipping `mod_fx_laws` (the laws are VERIFIED against the oracle, D314); the flip is the owner's decision and needs the 17-clip mean and the ranked score on a local session first (D22, D136). No default was flipped.

## Follow-ups

1. Local 17-clip run with `--mod-fx-laws`: done, [mod-fx-laws-default-flip](mod-fx-laws-default-flip.md) (D380; the flip followed). The ranked-score run needs the per-program LLE captures and was not run.
2. (Done: the isolated `--mod-fx-laws` run above.)
