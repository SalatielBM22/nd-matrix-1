# B3 key stage on the firmware processor `0x121E2B` (opt-in `--b3-processor on`)

**Checked:** 2026-12-05
**Sources (local, never committed):** the PNO core 1 image `target/PNO/core1_sram.bin`, `sharc-chain` (oracle), the ARM boot log `target/bulk/pno_core1.script`, the ARM captures of `tools/organ_bass_state.py capture --model 0` and `tools/organ_bass_voice.py --model 0` (key-down words per key and per footage), the user's OS v1.66 update file (`NS4_WAVE_TABLES`), the Part A video clip (`tools/emu_vs_hw.py`, segment `organ_b3`). Tracked derived data (class D, our own captures, numbers only): [b3-fw-keys.csv](data/b3-fw-keys.csv), [b3-voice-slots.csv](data/b3-voice-slots.csv), [b3-stage-lines.csv](data/b3-stage-lines.csv), [emu_vs_hw_b3_stage.json](data/emu_vs_hw_b3_stage.json). Builds on [b3-processor-fw](b3-processor-fw.md) (D286).
**Question:** can the bit-exact B3 processor be driven by the key-down words of the real ARM, per drawbar footage, so that it replaces the B3 tail as an opt-in engine stage, and does that move the B3 clip score?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Answer in short

| Item | Result | Tag |
|---|---|---|
| Stage | `B3BassStage::new_b3` runs the generator `0x121BBE` and the B3 processor `0x121E2B` on the firmware machine, fed per key by `organ/b3_fw_keys.rs` (generator weights `DM 0x95122 + (note - 36)`, window 1 `DM 0x951F1 + k` for the drawbar item, window 2 `DM 0x95241 + k` for the percussion item, gain word `G = phi(S)` at `DM 0xB44C9`, voice records at `0x954E6 / 0x9559C / 0xB4246`) | VERIFIED (words equal the capture, `the_chord_windows_equal_the_captured_words`) |
| Per footage increments | One ARM run per drawbar at level 8 gives the nine footage rows of 85 keys (24..108); the engine scales the window increments and the `S` step by the firmware drawbar law `[0,3,6,13,22,39,62,87,127]/127` | EMPIRICAL (law verified by the `d400000000` line case) |
| Lines against the oracle | Seven cases (`c60_64_67`, `c60`, `c72`, `c48_55_64_67`, `c36_60_84`, `d888888888`, `d400000000`), every Hann line above 5% of the strongest (8192 points at the DSP rate after 1,200 samples): **stage / oracle within 0.1 dB** | VERIFIED (`every_oracle_line_of_the_seven_cases_matches_within_a_tenth_of_a_db`, needs the update file) |
| Bit equality | **Not reached**: the per-press voice slot (press number mod 5) is permuted against the oracle in a chord, the ARM jitter of the slot records `0x954E6 / 0x9559C / 0xB4246` is not decoded. Lines are the same, sample order of the voices differs | VERIFIED (0 of 48 calls bit equal, windows / weights / `G` equal) |
| B3 clip (`organ_b3`, merged Transkun stream, `--tone-source b3wheels --firmware-routing --b3-tail on --organ-level firmware`) | tail (default): score **7.57**; `--b3-processor on`: score **7.56**; RMS gap -0.7 against -7.6 dB; presence -12.2 against -13.6, brilliance -9.5 against -7.6, mid +3.2 against +2.6 dB | EMPIRICAL (`emu_vs_hw_b3_stage.json`) |

## 2. What the clip says

The processor replaces the 34 point tail table by the real stage and keeps the same score: the band shape is set by what follows (rotary, amp, reverb, drive), not by the dry processor, which the line test already shows equal to the oracle. The level is 7 dB lower than the tail because the tail table carried a fitted level (D22), while the stage plays the firmware gain times `DRY_GAIN` (`organ/b3_weights.rs`) and the layer bus gain; no fit is applied. No claim of a closer clip is made.

**Superseded (2026-12-22):** the key-down tables behind this section were captured with the wrong gain. With the corrected tables the `STAGE_FIT = 1.76` of section 5 is gone ([organ-keydown-gain](organ-keydown-gain.md)); the clip rows here were not re-run.

## 3. Limits

- Percussion (wired 2026-12-22): the stage writes the block of `organ/b3_perc_fw.rs` for the layer's settings, the window 2 words of the chosen harmonic and the gate of the held keys; the processor does the rest ([organ-percussion-consumer](organ-percussion-consumer.md)). Test `the_stage_plays_the_percussion_harmonic_from_the_first_key`: on key 60 with only the 8 ft drawbar the 2nd (or 3rd) harmonic line is above half the 8 ft line with percussion on, below 0.05 of it off. Poly percussion is not modelled.
- Per-press voice slot jitter (above); lines are exact, samples are not.
- The B3 stage is for `OrganModel::B3` layers with `ToneWheelSource::B3Wheels`, not Bass mode, and it replaces the tail.
- Real time cost: same machine as the Bass stage (D192).

## 4. Leslie chain install gap (D171, D172, D190)

Re-checked with this change: `tools/msg_script_scan.py` over the boot L2 script `target/bulk/pno_l2.script` finds 0 messages (it is a memory image, `0x200C0000..`, not DSP stores), and over `target/bulk/pno_core1.script` finds 0 stores in `0xC2E00..0xC3100`. The input still missing, with addresses: the writer of the chain head `DM 0xC2F48` (and `0xC2F82 / 0xC2FBC / 0xC2FD6`) and of the element words `E-28..E-25` of the `0x1256AD` element. The ARM never sends them (D190 rows 1 to 4), so they are written by DSP-side code that runs from the boot L2 image (5,910 words, D138) which the oracle does not execute. Next step that can close it: run the L2 boot code of `core1_l2.bin` on `sharc-chain` from the L2 entry the ARM starts and watch the first store into `0xC2E00..0xC3100`; this needs the L2 entry address and the SPI block download words `0xC0240548` modelled, which are not in the logs.

## 5. Level and the Leslie hypothesis (follow-up of PR 844, D291)

**Level.** The RMS gap of -7.6 dB (stage) against -0.7 dB (tail) is not lost inside the stage. Layer renders of single keys (`the_layer_stage_sits_at_the_tail_level_within_one_db`) show the legacy tail path at 1.65 to 1.85 times (mean 1.76, +4.9 dB) the oracle line amplitude on the same ARM key words: 16 ft and 8 ft of key 60 (1.77, 1.76), 8 ft of key 36 (1.85) and 84 (1.65). The stage lines equal the oracle (s1), `G = phi(S)` moves the output by under 3% (`0xB44C9` = 0 against 0.0334), the window words (`0x951F1..`) set the level (zeroing them drops the RMS 4.2 times), `DM 0xB44C0 = 1.0` is written by the boot. The tail's key weights came from an all-footage capture with an assumed split ([b3-tail-bootstate](b3-tail-bootstate.md)); the per footage captures supersede them. The output level law `K` (`output_level.rs`: B3 needs +11.3 dB on the tail, K = 3) was fitted with the hotter tail, so the opt-in stage carries `STAGE_FIT = 1.76` (EMPIRICAL, derived from the line ratios, not from the clip). Clip (`emu_vs_hw_b3_stage.json`, `proc_fit`): RMS gap -2.8 dB (was -7.6); presence -16.0 and brilliance -12.4 dB re RMS (tail -12.2 and -9.5), score 9.04 against 7.57: the level is nearer, the spectrum is darker, so the clip score does not improve. The part of the level that is still missing sits after `0x121E2B` (chain gain `K`, the Leslie chain, OQ16).

**Bug fixed.** A drawbar move after a key-down (or the first render after a key-down) never reached the machine DM words (`B3Keys::set_drawbars` rebuilt the tables, `push_state` ran only at key events). `B3BassStage::set_b3_drawbars` now pushes (`a_drawbar_move_while_a_key_is_held_updates_the_window_words`).

**Leslie: the L2 block is not code.** The 5,910 words the ARM writes to `0x200C0000..0x200F1CA0` (`target/bulk/pno_l2.script`, [arm-bulk-tables](arm-bulk-tables.md)) read as 11,820 int16 values of a smooth waveform table (starts -1859, -1200, -578, 0, 531, 1011; peak 16,383; mean absolute step 0.32 of the standard deviation), copied by the block copier `0xC01C0B3C` from a segment list, 5,910 words for PNO once and for ORG twice, and [arm-boot-state](arm-boot-state.md) s1 found that no pass chain reads it. It has no entry address to execute. A literal scan of the block for `0x1256AD`, `0xC2F48`, `0xC2F82`, `0xC2E06`, `0x1237F8` (three byte layouts) finds none. So candidate (a) of [b3-leslie-install-hunt](b3-leslie-install-hunt.md) (an L2 code routine that installs the chain) is refuted as stated; what stays open is the consumer of the table (DMA, [arm-boot-state](arm-boot-state.md)) and, as before, the writer of the chain head and element words.

## 6. Cost and the native B3 processor (2026-12-22)

The processor `0x121E2B` (1,118 rows, FNV `237b7b309a5dc1ba`) is written as equations like the Bass one (D299): `organ/b3_bass_fw/native/b3_proc.rs` calls, per frame, a 40 pair ring dot product (`b3_head::head`), eight lattice sections and the output biquads (the Bass code), the first delay line (Bass), a second ring dot product with a biquad, the shaper (`if gt`, float `clip`, `if lt`) and a filter (`b3_mid`), a second delay line of 30 pairs, the mix (`b3_head::mix`) and the last output stage (Bass).

| Check | Result | Tag |
|---|---|---|
| Against the compiled interpreter, whole DM window and both output words after every call | equal: 600 calls of the oracle chord (from call 300 with every data register, index register and flag scrambled), 8 random windows, 24 random states including NaN and Inf (`native::tests_b3`, OS v1.66 and v1.68 files) | VERIFIED |
| The random state reaches the shaper branches | negating the `gt` test, dropping the `lt` branch or the `clip` each fails `the_b3_processor_agrees_on_random_state` (checked by hand once) | VERIFIED |
| Fast mode (`--b3-processor-fast on`) | -121.7 dB RMS of the signal against the exact stage over 4,000 calls of the chord with percussion on (`fast_b3_output_stays_close_to_the_exact_one`, limit -90) | VERIFIED |

Cost, release build, one shared cloud host, OS v1.66 file:

| Measurement | Interpreted processor | Native exact | Native fast |
|---|---|---|---|
| `organ_fw_bench`, s of CPU per second of audio | 0.385 to 0.397 | 0.315 | 0.075 |
| `ns4 bench --scenario organ-b3` / `organ-b3-fast`, ms per 128 frame block (mean) | 1.72 | 1.38 to 1.44 | 0.75 to 0.76 |

`f64` arithmetic inside the interpreter gives no speedup (0.224 against 0.225 s/s for the processor alone), so the dispatch is the cost of the interpreter and the 40 bit float is the cost of the native code. Exact mode stays over the 0.8 ms budget. Fast mode meets it, and stays off by default because it changes output bits.

## Implications

- The B3 stage is available opt-in; a default flip needs an A/B listening and the owner's OK (D22).
- The B3 clip gap is not in the dry processor.

## Follow-ups

1. Decode the per-press slot jitter to reach bit equality.
2. (Done 2026-12-22, section 3.) Wire the percussion words of D284 (b3_perc_fw.rs). Reported by the percussion session (its oracle render, not re-run here): `0x121E2B` ignores the percussion block `DM 0xB44B6..0xB44BE / 0xB44EB`, the percussion key weight `0x95241 + n - 24` and the carrier `0xB44CB`; the only audible effect of percussion on is `DM 0xB44C0 = 0.7` (RMS ratio 0.7), the other percussion item words (5th voice record `0x954FA..`, `0xB4252..`) change the peak by about -25 dB. So the stage needs the ARM key-down words of the percussion item plus `0xB44C0 = 0.7`, no percussion partial.
3. L2 boot code execution for the Leslie install (section 4).
