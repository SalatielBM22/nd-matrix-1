# FX defaults: preset reset against the `reverb_mix` default (bean ns4-3o4j)

- **Checked:** 2026-12-20
- **Sources (local, never committed):** the factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (384 programs). Derived data committed: [fx-defaults-reset-sweep.csv](data/fx-defaults-reset-sweep.csv), [fx-defaults-census.csv](data/fx-defaults-census.csv). The word table itself (`fw_defaults_table.rs`, `tools/fx_defaults.py`, ARM edit table) is D101, D308 and [fx-defaults-flip](fx-defaults-flip.md); this note adds no new firmware reading.
- **Question:** the parity audit row 4 says `--fx-defaults-firmware` moves 341 programs and makes the Vox clip +1.13 worse. How much of that is the `reverb_mix` default and how much is the flag overwriting the saved FX settings of a loaded program?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

The flag ran after the program load (`build_engine_at`: `apply_program`, then `FirmwareOptions::apply_to`), so it rewrote the saved amounts of every loaded chain with the table words. That is a preset reset, not a default: on hardware a program recall sets the saved values, and the table words apply only to a layer that holds no program. The flag now skips chains that took a program (`LayerFxChain::program_loaded`), and two ablation flags reproduce the old behaviour so the two effects can be measured apart.

| Flag (sweep variant) | What it writes | Programs that change at all | Over the criterion (3 dB RMS or 500 Hz) | Largest RMS change |
|---|---|---|---|---|
| `--fx-defaults-firmware` (`fx_defaults`), now | table words into chains without a program | **0** of 384 | **0** | 0.00 dB |
| `--fx-defaults-reset-firmware` (`fx_defaults_reset`) | all 8 words over the loaded program (the old flag) | 380 | 56 | 9.31 dB |
| `--fx-defaults-reset7-firmware` (`fx_defaults_reset7`) | the 7 words without `reverb_mix` | 307 | 53 | 9.96 dB |

Reading (VERIFIED by the sweep, `fw_parity_sweep --variants fx_defaults,fx_defaults_reset,fx_defaults_reset7`, 0 NaN, 0 Inf, 0 new peaks over 1.0):

- The preset reset of the seven words that are already the constructor default (D308) causes 53 of the 56 programs over the criterion. The `reverb_mix` word adds 3 programs over it; it changes the RMS of 261 programs by more than 0.05 dB, always small.
- Vintage Vox J3 (A:84, the Vox clip): reset 2.16 dB RMS, reset7 2.25 dB RMS. These are render levels: the overwrite of the saved FX amounts dominates the render change, but the audit's +1.13 is a hardware-clip band score that was not re-run, so the reverb word is not ruled out as part of it. Which of the seven words moves it was not separated (the per-word ablation needs one flag per word); the clip score itself was not re-run (the Part A slices are not on this machine, [firmware-parity-audit](firmware-parity-audit.md) s1).
- The audit's "341 programs, 55 over" and this run's 380 and 56 differ (the sweep was re-run on today's `main`; the audit's exact counting was not reproduced, ASSUMED to be a movement threshold plus later default changes).

## 2. What the saved programs hold (`fx_defaults_census`)

`cargo run --release -p nord-tools --bin fx_defaults_census -- <backup.ns4b> --out docs/research/data/fx-defaults-census.csv`. Chains are the 7 FX chains of 384 programs (2688); a disabled effect is stored as 0, so the non-zero column is the one that sounds.

| Word | Firmware default | Chains whose saved value differs | Of those, saved value non-zero |
|---|---|---|---|
| `mod1_amount` | 0.504 | 2676 | 164 |
| `mod2_amount` | 0.504 | 2672 | 377 |
| `eq_mid_freq_hz` | 999 | 507 | 507 |
| `comp_amount` | 0.748 | 2688 | 332 |
| `delay_time_ms` | 250 | 1565 | 1565 |
| `delay_mix` | 0.504 | 2674 | 382 |
| `delay_feedback` | 0.504 | 565 | 379 |
| `reverb_mix` | 0.299 | 2632 | 1302 |

Programs almost never save the table words: a recall always overwrites them, which is why a default must not be applied after a load. `delay_time_ms` and `eq_mid_freq_hz` have no zero state (the loader writes the saved time and frequency even for a disabled block).

## 3. What stays open

- `reverb_mix` 0.299 as the default for a bare layer: [fx-defaults-flip](fx-defaults-flip.md) found the engine reverb closer to the firmware model with the smaller amount (known level gap, D91), so it stays opt-in. The default flip needs the D22 guard and the owner's approval; neither is requested here. The flag no longer changes any of the 384 factory programs (sweep above: 0 change, 0 NaN/Inf, no new peak); the `tools/synth_validate.py` 17-clip mean was not run, because no default changed.
- An init-patch hardware clip (OQ34) and the Mod 1 / Mod 2 rate defaults in Hz per type.

## Implications

- The audit's Vox +1.13 was measured with the old preset reset in the flag; `--fx-defaults-firmware` no longer carries that reset. How much of the +1.13 each word caused is not established (clip score not re-run).
- A bare engine (no program) is the only place the flag acts: `reverb_mix` 0.15 to 0.299.

## Follow-ups

1. Owner: decide whether a bare layer should start at `reverb_mix` 0.299 once the reverb level gap is closed (D308 follow-up 1).
2. If the Vox clip slice is recovered: clip-score ablation (8 words, 7 words, reverb only) on A:84; this is what closes the Vox criterion of bean ns4-3o4j.
