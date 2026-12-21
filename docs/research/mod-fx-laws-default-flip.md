# `--mod-fx-laws` as the core default: the 17-clip guard and the 384-program sweep (D380)

- **Checked:** 2026-12-21
- **Sources (local, never committed):** `main` at `65c67de14` before the flip (binaries built with `cargo +1.100.0`, `CARGO_TARGET_DIR=target/ci1100`); `tools/synth_validate.py` (17 clips, variant `strip+st+tbl`, Part A video `_zksT69H30c`, six Audible Genius lesson clips cut with `ffmpeg -ac 2 -ar 48000`); `program_sweep` over the 384 factory programs of `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; numbers in [mod_fx_laws_default_flip.json](data/mod_fx_laws_default_flip.json). Parents: [mod-fx-laws-guard](mod-fx-laws-guard.md) (the cloud run of D367), D314.
- **Question:** the two measurements D367 could not run (17-clip mean, per-clip bar) and the default flip it proposed: does `FirmwareFx::mod_fx_laws` pass D22 / D136 as the default?

## 1. The 17-clip guard (VERIFIED, reproducible)

Same build, same windows, one run per side; only `--extra=--mod-fx-laws` differs:

```bash
V="NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm"; B="Nord Stage 4 Factory Restore RevK v1.66.ns4b"
uv run python tools/synth_validate.py run --video "$V" --backup "$B" --workdir W_old --ag-dir AG --variants strip+st+tbl --out old.json
uv run python tools/synth_validate.py run --video "$V" --backup "$B" --workdir W_new --ag-dir AG --variants strip+st+tbl "--extra=--mod-fx-laws" --out new.json
```

| Mean over 17 clips | laws off (before D380) | laws on | change |
|---|---|---|---|
| 5-band score (D22 `SCORE_BANDS`, `strip+st+tbl`) | 3.4800 | 3.4806 | +0.0006 (one clip, +0.01) |
| 6-band score (air band added) | 4.3524 | 4.3493 | -0.0031 (better) |
| `legacy` variant, 5-band | 6.0259 | 6.0288 | +0.0029 (`mega_line` 2.49 to 2.54) |
| `legacy` variant, 6-band | 7.1727 | 7.1659 | -0.0068 (better) |

Per clip (5-band score, `strip+st+tbl`; the score has a 0.01 resolution): 16 of 17 clips are identical to the digit. `mega_line` (`Bank A/Mega Line Whl`, Part A) moves 2.89 to 2.90 (5-band, +0.010) and 2.64 to 2.59 (6-band, -0.053): mid band 400 to 1500 Hz -7.05 to -6.91 dB, presence -2.97 to -3.09, brilliance -1.86 to -1.96, air -1.39 to -1.01; RMS -1.56 dB on both sides. The largest per-clip loss is 0.010, 30 times under the 0.3 bar of D367, and no clip is near the 3 dB band bar. The six AG clips are identical by construction: `ag_synth` builds a bare `SynthLayer` with no layer FX chain, so the Mod 1 / Mod 2 laws cannot reach them.

The mean is not better by the letter of D22: 3.4800 to 3.4806 is one 0.01 step of one clip over 17 (+0.0006), and the 6-band mean improves. It is a tie at the resolution of the score, not a regression the laws cause; the flip is the owner's decision and the owner approved it on 2026-12-21 and confirmed it with these exact numbers the same day ("sim, aprovo o Mod 1 como padrão", D380).

## 2. The 384-program sweep (VERIFIED)

`program_sweep` in chunks of 40 programs (notes C3 G3 E4 C5, velocity 100, 96,000 frames), without and with `--mod-fx-laws`, with the build above (`default` and `firmware` modes):

| Check | `default` | `firmware` |
|---|---|---|
| programs with NaN or Inf | 0 | 0 |
| silent programs / new silence | 0 / 0 | 0 / 0 |
| programs with peak > 1.0 | 0 | 0 |
| programs with identical statistics | 367 | 367 |
| programs that move (17) with rms change > 0.1 dB / > 0.01 dB | 4 / 13 | 4 / 14 |
| mean rms change over the bank | +0.0037 dB | +0.0032 dB |

Largest movers, `default`: `F/Time Warp Saw` +0.60 dB (peak +0.050), `B/Roto EP Ondre J` +0.30, `F/Unclocked Pad` +0.19, `E/Spin Wurly II` +0.12, then `F/Necklace Upright` 0.06, `A/Stereo Wah Clav` 0.05, `A/B3 Old Forest` 0.04. `firmware`: Time Warp Saw +0.51, Roto EP Ondre J +0.35, Unclocked Pad +0.15, `A/B3 Old Forest` -0.11. These equal the cloud run of D367 to the digit (0.60 / 0.30 / 0.19 / 0.12).

## 3. Diagnosis of the movers

The laws change the Mod 1 `RM` and `A-WAH` rate words (128-entry table, `(v / 256)^2`) and the Mod 2 `ENS` and `SPIN` coefficients (D314). Counted over the decoded programs (an enabled Mod 1 of raw type 4 to 7 or an enabled Mod 2 of raw type 8 to 11 on any layer): 24 programs use such a type, and all 17 that move are among them; the other 360 render bit-identical. The 7 law users that do not move (`A/Horizon Whl`, `A/Supreme Mdrn Whl`, `D/70s CP Strings`, `D/Rotor EP`, `E/Simple Tune`, `F/Chop Sync Whl`, `F/Clean Marimba AT`) sit on rates where the exact word equals the knot interpolation, or on a layer that is silent in the sweep notes. A different rate moves the modulation phase, not the level: the rms change is at most 0.6 dB. The only clip with a hardware reference that moves is `mega_line` (Mega Line Whl, `A:48 MULTI + SUPER x3 LP12`), and its bands move by at most 0.38 dB (air).

## 4. Listening set (local, not committed)

`C:\tmp\mod1-flip-listen`, 48 kHz 24-bit stereo, no normalisation:

| Clip | A (laws off) | B (new default) | C |
|---|---|---|---|
| `megaline_*` (Part A `Mega Line Whl`, the only guard clip that moves; 40 s) | `megaline_A_legacy_mod_fx_laws_off.wav` | `megaline_B_new_default_laws_on.wav` | hardware slice lowered by 1.5 dB to B's RMS (RMS 0.0771 against 0.0912) |
| `timewarpsaw_*` (`Bank F/Time Warp Saw`, notes C3 G3 E4 C5, 6 s) | A rms 0.0142 | B rms 0.0152 | no hardware clip |
| `rotoep_*` (`Bank B/Roto EP Ondre J`, same notes, 6 s) | A rms 0.0623 | B rms 0.0645 | no hardware clip |

`megaline` A against B: difference at -9.8 dB re B (the two modulation phases are not the same); levels equal to 0.001.

`render_hash` (default scenario) before and after the flip: `fb0ed548cda6e7b2f05f1fc1e83a23f38f8532f17d3488d0416fcd2c4ce68403` both, so no pin moves. The full Rust workspace tests, clippy `-D warnings` (Rust 1.100.0), fmt, ruff, `check_tests.py` and `check_fw_derived.py` pass; `pytest` passes except `test_release_installers.py::test_macos_pkg_component_preinstall_scripts_remove_legacy_bundles` (an executable-bit check of a shell script on Windows, unrelated to this change).

## Implications

- The health guard and the clip bar pass (peak move 0.010 against the 0.3 bar; 0 NaN / Inf / new silence / peak > 1.0; 17 of 384 programs move, 4 above 0.1 dB, none above 0.6 dB); the 5-band mean is a tie (+0.0006) and the 6-band mean is better.
- The ranked program score of D22 (384 programs against LLE captures) was not re-run: it needs `target/bulk/` captures. The laws are VERIFIED against the oracle at every value (D314), which is stronger than a per-program rank.

## Follow-ups

0. `data/firmware-parity-audit.json` keeps its `fx_mod_fx_laws` entry: it is the recorded measurement of the opt-in run (384 programs, 8 moved, max 0.375 dB), not a list of current variants; the `parity_variants.rs` entry is removed because the laws are the default now.

1. Hardware clips for ENS, SPIN, RM and A-WAH programs (none exists; the only one in the 17 is `mega_line`).
2. `--chorus-ext40` (D365) and `--pump-clock-law` (D316) stay opt-in; they are separate decisions.
