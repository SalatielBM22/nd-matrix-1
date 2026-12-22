# Effect `ASSUMED` tags: which ones the firmware answers

- **Checked:** 2026-12-22
- **Sources:** `crates/nord-core/src/fx/` (all `ASSUMED` mentions outside Leslie, cabinet and master compressor / EQ), `firmware_fx.rs` defaults, [fx-delay-tempo](fx-delay-tempo.md), [fx-type-map](fx-type-map.md), [fx-mod-types](fx-mod-types.md), [assumed-constants-audit](assumed-constants-audit.md).
- **Question:** which of the effect `ASSUMED` constants can the firmware settle now?

## Result

Many are on engine models that a loaded program no longer runs (`FirmwareFx::DEFAULT` is `ALL`). Mod 1 and Mod 2 models still play by default after a panel edit, which clears the program's raw words (`clear_mod1_firmware_words`, `clear_mod2_firmware_words`); only the reverb FDN is reached by switching a port off alone. None of this confirms their values, so they stay `ASSUMED`.

| Constant | Verdict |
|---|---|
| Swing divisions (`tables.rs`) | ARM answers: 1.16 / 0.58 / 0.29 beats. Program path already uses them; engine path opt-in `--fx-delay-swing` (D1084). The other 14 lengths and the order equal the ARM table |
| `amp_variation` "no DSP difference" (`mod.rs`) | Stale comment: it selects the II amp types of the firmware stage. Comment fixed |
| `mod2_spin.rs`, `reverb_variation.rs` "no firmware DSP is decoded" | Stale: loaded programs run `FwMod2`, and every reverb type runs a firmware routine. Comments fixed. Spin / Ensemble still play after a panel edit |
| `modulation.rs` A-PAN / TREM shapes | Still reached under Master Clock sync and with no raw value; the firmware stage is free running only |
| `modulation.rs` pedal CHOR and Bi-Phase variation values | Played after a panel edit and with `--legacy-mod2` |
| `mod1_dynamic.rs` A-WAH envelope, sweep and gain; PUMP duck and pedal thresholds | Loaded programs run the VERIFIED firmware routines (`fw_awah`, `fw_pump`). These constants play after a panel edit or with the port off. They stay `ASSUMED` / `EMPIRICAL`. Stale header fixed |
| PUMP 32 beat phase span (`fw_pump_clock.rs`, `SYNC_STEPS`) | Answered at the writer: one wrap per 32 beats ([pump-clock-writer](pump-clock-writer.md), D316). That the FX core reads this word stays `EMPIRICAL`. Stale tag fixed |
| Remaining notes in the firmware port files (`fw_delay`, `fw_rvb_*`, `fw_pe40`, `fw_mod2`, `canon_rate` and the like) | Not retried |
| Mod 1 LFO rate range (`mod1_rate.rs`) | Not settled: the calls per frame of the piano and organ units is open (OQ21) |
| Delay feedback effects (`delay.rs`, `types.rs`) | Not settled: no activation path found (fx-delay-tempo s3) |
| Sync time hand-off (`fw_delay_sync.rs`) | Not settled: the clock object does not notify the unit in the harness |
| Analog delay drive (`delay.rs`) | Not settled: waveshaper words not decoded |
| Amp EQ shelf corners, mid Q, gain step (`tables.rs`, `fw_map.rs`) | Left to the comp / EQ sessions |
| Model meanings (`fw_allpass`, `fw_amp_drive`, `fw_tone_stack`, `fw_coeffs`), ring sizes and per unit words (`fw_mod1_data`, `fw_mod2*`), 43.4 kHz coefficients (`fw_mod1_rest`, `fw_vibe_stage`) | Not retried: each needs its own capture |
| `bypass.rs`, `idle_skip.rs`, `canon_rate.rs`, `fw_rate_match.rs` | Not firmware behaviour (host design choices) |

## Implications

- One audible difference was left between the firmware and a default-reachable path: the panel-set swing delay.
- The reverb FDN is the one model duplicated on every default path. The Mod 1 / Mod 2 models can go only once a panel edit can produce firmware words.

## Follow-ups

1. Capture the piano and organ units' Mod 1 call count (OQ21).
2. Advance the harness time base so the clock object notifies the delay unit.
