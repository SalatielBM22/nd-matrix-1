# `--leslie firmware` as the default: the evidence for the owner (no flip)

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `docs/research/data/emu_vs_hw_b3_leslie_dark_results.json` and `emu_vs_hw_b3_merged_leslie.json` (the committed `tools/emu_vs_hw.py` runs, clip `organ_b3`: Part A at 238 s, 25 s, `B3 Chords n Solo`), a scratch flip of `FirmwareOptions::default().leslie_firmware` (reverted, not in this PR) run through `cargo test -p nord-core --test golden_render` and `--lib`, `ns4 render-patch` timing (release), [b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md) (PR 856 branch, by path). Numbers only.
- **Question (orchestrating session):** what changes, and what blocks, if `--leslie firmware` becomes the default for organ layers with the rotary on (D22 held it; D63, D94, D98).

## 1. Before / after on the only Leslie hardware clip

`organ_b3` is the only clip with a hardware Leslie (one program, one 25 s passage); there is no second clip. Emulator minus hardware, dB re RMS (held notes as the stream says). Before = engine rotary (`default`), after = `leslie-fw` (ring `advance`, the opt-in default), from `emu_vs_hw_b3_leslie_dark_results.json`:

| Note stream | Notes | Score default | Score leslie-fw | RMS d | sub d | mid d | presence d | brilliance d |
|---|---|---|---|---|---|---|---|---|
| confirmed (video) | 101 | 5.45 | **2.72** | 0.91 to -6.55 | -0.65 to -1.94 | 3.52 to 4.42 | -10.02 to -2.35 | -12.83 to -3.23 |
| all detected | 285 | 5.98 | **3.85** | 5.98 to -1.40 | 9.57 to 9.71 | 3.27 to 4.21 | -8.96 to -0.71 | -7.63 to -2.49 |
| z36 (MIDI 36..59) | 204 | 7.35 | **4.63** | 3.91 to -3.66 | 4.25 to 4.33 | 3.22 to 4.43 | -16.87 to -7.50 | -12.16 to -4.66 |
| z60 (60..71) | 72 | 5.90 | **5.02** | 0.56 to -6.59 | 14.44 to 14.07 | 2.13 to 2.69 | -4.05 to 3.29 | -8.43 to -3.12 |
| z72 (72..108) | 6 | 9.86 | 15.42 | -11.89 to -12.89 | -21.12 to -28.79 | 3.15 to -3.80 | 8.87 to 13.96 | 11.63 to 15.83 |
| transkun (replay) | 525 | **5.56** | 5.63 | 0.40 to -4.18 | 6.99 to 3.84 | 4.16 to 2.95 | 2.70 to 8.23 | 10.02 to 5.45 |
| merged 0.3 s | 96 | **4.04** | 5.80 | 3.50 to -3.09 | 10.45 to 9.55 | 4.09 to 4.51 | -3.00 to 4.82 | 1.27 to 5.68 |

Ring variants on the 96 note stream with audio offsets (`emu_vs_hw_b3_merged_leslie.json`, `audio_rings`): default 4.52, `fw-advance` 5.6, `fw-frozen` 5.11, `fw-ringfw` 8.91 (presence +8.9, brilliance +23.3 dB). Reading: the firmware Leslie wins on the three streams that hold the real note set (confirmed, all, z36), loses on the replay and merged streams and on the six top octave notes; brilliance and presence move toward zero or past it depending on the stream. The measured gap does not pick one answer: **one clip, one speed history, stream dependent sign** (EMPIRICAL).

## 2. What a flip would change in the repository

| Item | Result | Status |
|---|---|---|
| `golden_render` segments and `render_hash` | **No baseline moves**: with the default switched in a scratch copy `every_engine_segment_matches_its_golden_fingerprint` and `sha256_matches_the_standard_vectors` pass (the segments do not apply `FirmwareOptions`) | VERIFIED (run) |
| Unit tests that assert the default | 5 fail and would be edited: `organ::leslie_tests::the_option_parses_and_applies_to_both_layers`, `render_opts::ports_tests::mod2_is_the_default_and_legacy_mod2_turns_it_off`, `render_opts::ports_tests::apply_exact_switches_the_firmware_leslie_on_and_off_and_keeps_its_state`, `render_opts::tests::firmware_routing_is_the_default_and_legacy_routing_turns_it_off`, `render_opts::tests::summary_lists_active_paths`; 2,251 of the 2,256 `nord-core` lib tests pass | VERIFIED (run) |
| Other baselines | `program_sweep`, the plugin LLE bridge golden and GUI presets (`firmware_panel/presets.rs`) were not run with the flip; the GUI presets copy `leslie_firmware` and would need the flag | NOT RUN |
| Opt-out | `--legacy-leslie` (also set by `--legacy-all`), the D279 / D281 / D282 pattern (`--firmware-leslie` / `--leslie firmware` stay accepted, the legacy flag wins); GUI Firmware panel preset carries it | PROPOSED |

## 3. CPU cost (PRD budget 0.8 ms per block, TD-14 / TD-15)

`ns4 render-patch "B3 Chords n Solo" --notes 48,60,64,67,72 --frames 960000 --hold 900000 --firmware-all --firmware-routing`, release, 20 s of audio at 48 kHz, wall time, three runs each: engine rotary **9.8 to 11.0 s**, `--leslie firmware` **34.7 to 35.8 s**, with `--leslie-ring firmware` 34.8 to 35.2 s. The Leslie adds about **24.5 s per 20 s, 1.2 s of CPU per second of audio**: not real time on the host, and about 2x the 0.8 ms block budget for a 64 frame block (1.33 ms of audio costs about 1.6 ms). This is the single precision `FwLeslie` (the opt-in path; `FwLeslieE40` is slower). The port runs the instruction stream of the PNO routine (about 1,885 steps per call, 2 frames per call). EMPIRICAL (one host, no block level profiler).

## 4. Blockers

1. **CPU**: 1.2x real time (section 3) needs a compiled or specialised form of the routine before any default; TD-15 already tracks the B3 Bass stage in the same state.
2. **Ring DMA history**: the hardware ring DMA is not modelled; the ring that matches the real chain (`firmware`) is the worst against the hardware clip (8.91), `advance` is a surrogate fitted to one clip ([b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md), `fx-leslie.md` s10).
3. **Rotor speeds**: the speed words and ramp are shared (D63) but the clip's speed history is unknown (D94); the run of the stream decides the sign of the gap.
4. **Sub band**: +9.5 to +14 dB over most streams under both Leslies (the surrogate history ring, D94), unchanged by the flip.
5. **Level**: the booted firmware level is about -50 dB; the clip shows RMS -3 to -7 dB under with `leslie-fw`, so the level stage that restores it on hardware (`--leslie-gain-db`) is still open (D22 criterion 2 not met for the gain).

## 5. Recommendation

**Do not flip.** D22 criteria are not met: (1) the algorithm is bit exact, (2) the ARM mapping of the send gains and speeds is now VERIFIED ([b3-leslie-send-gains](b3-leslie-send-gains.md)), but (3) the end to end comparison is mixed (better on the real note set, worse on two others), the ring history is a surrogate, and the CPU cost is 1.2x real time. Keep `--leslie firmware` opt-in. Revisit when a compiled port reaches under 0.4 ms per block and a second hardware clip (a lone note with a known speed) exists. If the owner wants the flip anyway, the change is small: `leslie_firmware: true` in `FirmwareOptions::default()`, `--legacy-leslie` in the parser, summary and `legacy_all`, the five tests above, the GUI preset, and a CPU warning in the Firmware panel; no `golden_render` baseline moves.

## Follow-ups

- Run `program_sweep` and the plugin bridge golden with the scratch flip to complete section 2.
- A second hardware clip with a lone note and a stated rotor speed; the ring DMA history model.
