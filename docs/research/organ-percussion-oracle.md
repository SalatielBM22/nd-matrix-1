# Percussion block `DM 0xB44B6..` against the firmware processor (oracle render)

Checked: 2026-12-05.

Sources: the bit exact B3 processor `0x121E2B` + generator `0x121BBE` on the firmware machine (D286, `organ/b3_bass_fw/`, needs the user's OS update file; local-only, D20/D128), the real ARM key-down words of note 60 ([organ-percussion-oracle-words.csv](data/organ-percussion-oracle-words.csv), `tools/arm_organ_perc.py`), the whole PNO core 1 pass `sharc-pass` with the boot log; [organ-percussion-path](organ-percussion-path.md) (PR 837), [b3-processor-fw](b3-processor-fw.md).

**Superseded in part (2026-12-21, D465):** these runs never charged the envelope `DM 0xB44B4`, so the "block and weight are not read" reading is wrong; the consumer is `0x121E2B` itself ([organ-percussion-consumer](organ-percussion-consumer.md)). The dry gain 0.7 holds.

Question: do the percussion words the ARM sends (block `DM 0xB44B6..0xB44C0`, `0xB44EB`, the percussion key weight `DM 0x95241 + (n - 24) [+ 7]`, carrier `0xB44CB`) shape the audio in the firmware, so that the measured ratios (pole step 6.0x, soft -12.75 dB, fast +3.2 dB, 3rd harmonic +7) can be taken as native percussion parameters?

## 1. Method

`perc_oracle.rs` (tests, skip without `NS4_WAVE_TABLES`): machine = update-file image + the 40 word B3 install delta; apply the block of `perc_block(enabled, fast, soft)`, then the real key-down words of a case (`off_perc` = percussion off, `second` = enable, `third` = enable + harmonic settled); run 3,000 calls (2 frames each, 43,156 Hz, D266) and compare outputs word for word. Control runs mute single words.

## 2. Results

| Item | Result | Tag |
|---|---|---|
| Block variants (fast, soft, all four) with the same key words | output **bit identical** (max abs diff 0.0) | VERIFIED (test `with_an_uncharged_envelope_the_block_does_not_reach_the_output`) |
| Single block words changed by hand (`0xB44B6`, `B8`, `BA`, `BE` x 4, `0xB44EB = 1`, pole 0.9) | output bit identical (hash equal) | VERIFIED (run, probe, not kept as a test) |
| Percussion key weight `0x95241 + (n - 24)` and carrier `0xB44CB` muted, 2nd and 3rd harmonic | output bit identical | VERIFIED (test `with_an_uncharged_envelope_the_key_weight_and_carrier_are_silent`) |
| Dry gain `DM 0xB44C0` 1.0 to 0.7 (enable) with the same words | output rms ratio **0.700000** (every block variant) | VERIFIED (test `percussion_enable_scales_the_processor_output_by_the_dry_gain_0_7`) |
| Key-down with percussion items against without (same block) | max abs diff 2.6e-3 of a 4.5e-2 peak (-24.8 dB), **equal for the 2nd and the 3rd harmonic**: it comes from the drawbar write rule `T[note][n]` and the 5th voice record, not from the harmonic | VERIFIED (test `with_an_uncharged_envelope_the_item_words_change_only_the_drawbar_write_rule`) |
| `DM 0xB46A0..0xB46A5` (percussion path words of [b3-tone-source](b3-tone-source.md)) | nonzero with the percussion on, ramping 0.0014 / 0.0043 / 0.0050 at calls 1,000 / 2,000 / 3,000, the same for slow and fast, and they do not reach the output | VERIFIED (run) |
| Whole core 1 pass (`sharc-pass`, boot log, 6,000 passes, about 90 s per render) | on minus control (percussion key weight and carrier muted) is **exactly 0** | VERIFIED (run) |

## 3. Reading

- The processor `0x121E2B` does not read the percussion block nor make the percussion partial. The only audible effect of enabling the percussion in it is **the dry gain 0.7**, exact to 6 digits, for Normal and Soft alike, constant while enabled.
- So the roles of `0xB44B8` (pole), `0xB44BE` (level) and the 3rd harmonic item are **not confirmed** by the oracle and stay `ASSUMED`; their consumer is not in the processor and not in the 6,000 passes of the core 1 chain (the chain head `0x1256AD` is still never linked, D171, D172, D190, [b3-processor-fw](b3-processor-fw.md) s2). The ratios of PR 837 remain facts about the ARM words only.
- Therefore the native decay time constants (0.18 / 0.55 s) and gains (0.12 / 0.06) are **not** changed.

## 4. What is wired (opt-in)

`--b3-percussion-gain on` (`OrganLayer::set_percussion_fw_gain`): the drawbar bus scale while the percussion is enabled is 0.7 for Normal and Soft, and does not return to 1.0 when the envelope has decayed.

| Case | Oracle (enable / disable) | Native legacy | Native opt-in |
|---|---|---|---|
| Normal, envelope sounding | 0.7000 | 0.708 (+0.10 dB) | 0.700 (0.00 dB) |
| Soft | 0.7000 | 1.000 (+3.10 dB) | 0.700 (0.00 dB) |
| Normal or Soft, envelope below 1e-4 | 0.7000 | 1.000 (+3.10 dB) | 0.700 (0.00 dB) |

Numbers: unit tests `percussion_fw_gain` (legacy 0.708 / 1.0 unchanged by default, opt-in 0.7 everywhere). No hardware clip with percussion exists, so no before / after clip score; the default is **not** flipped (owner's call).

## Implications

- The percussion level in the firmware is a **dry gain step of -3.10 dB** with the percussion partial made elsewhere; adding the percussion partial with the PR 837 ratios would be a guess.
- Any B3 engine stage built on `0x121E2B` (PR 844) needs the dry gain 0.7 on percussion enable, nothing else from the block.

## Follow-ups

1. Done (D465): the consumer is `0x121E2B`, [organ-percussion-consumer](organ-percussion-consumer.md).
2. A hardware clip of a single held note with percussion Normal / Soft / Fast to score the opt-in against.
