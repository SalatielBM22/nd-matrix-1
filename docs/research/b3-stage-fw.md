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

## 3. Limits

- Percussion: window 2 is always written like the ARM does at key-down; the percussion on / off settings and the percussion words of D284 (`organ/b3_perc_fw.rs`, data only, effect not wired there either) are not wired here.
- Per-press voice slot jitter (above); lines are exact, samples are not.
- The B3 stage is for `OrganModel::B3` layers with `ToneWheelSource::B3Wheels`, not Bass mode, and it replaces the tail.
- Real time cost: same machine as the Bass stage (D192).

## 4. Leslie chain install gap (D171, D172, D190)

Re-checked with this change: `tools/msg_script_scan.py` over the boot L2 script `target/bulk/pno_l2.script` finds 0 messages (it is a memory image, `0x200C0000..`, not DSP stores), and over `target/bulk/pno_core1.script` finds 0 stores in `0xC2E00..0xC3100`. The input still missing, with addresses: the writer of the chain head `DM 0xC2F48` (and `0xC2F82 / 0xC2FBC / 0xC2FD6`) and of the element words `E-28..E-25` of the `0x1256AD` element. The ARM never sends them (D190 rows 1 to 4), so they are written by DSP-side code that runs from the boot L2 image (5,910 words, D138) which the oracle does not execute. Next step that can close it: run the L2 boot code of `core1_l2.bin` on `sharc-chain` from the L2 entry the ARM starts and watch the first store into `0xC2E00..0xC3100`; this needs the L2 entry address and the SPI block download words `0xC0240548` modelled, which are not in the logs.

## Implications

- The B3 stage is available opt-in; a default flip needs an A/B listening and the owner's OK (D22).
- The B3 clip gap is not in the dry processor.

## Follow-ups

1. Decode the per-press slot jitter to reach bit equality.
2. Wire the percussion words of D284 (b3_perc_fw.rs). Reported by the percussion session (its oracle render, not re-run here): `0x121E2B` ignores the percussion block `DM 0xB44B6..0xB44BE / 0xB44EB`, the percussion key weight `0x95241 + n - 24` and the carrier `0xB44CB`; the only audible effect of percussion on is `DM 0xB44C0 = 0.7` (RMS ratio 0.7), the other percussion item words (5th voice record `0x954FA..`, `0xB4252..`) change the peak by about -25 dB. So the stage needs the ARM key-down words of the percussion item plus `0xB44C0 = 0.7`, no percussion partial.
3. L2 boot code execution for the Leslie install (section 4).
