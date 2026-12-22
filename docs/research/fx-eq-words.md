# FX Amp EQ: words, gain law, the table `0x2f730c` and the compressor status

- **Checked:** 2026-11-14 (OS v1.66).
- **Sources (local, never committed):** [data/fx-param-fits.csv](data/fx-param-fits.csv) (ARM captures of `kAmpTreble`, `kAmpBass`, `kAmpMid`, `kAmpMidFreq` for the organ, piano and synth units), `target/fw_unpacked/bank0_CODE.bin` (table at file offset `0x2f730c`), the FX core 2 image listing of `0x1238FC` (`tools/adi_dis.py`), the ported routine `fx/fw_tone_stack.rs` (oracle golden `tests_resonant_golden.rs`).
- **Question:** which routine and words make the Amp EQ (treble, mid with sweep, bass), is the gain count to dB law the `2^(1/24)` ladder (TD-10), what is the table `0x2f730c` / stage gain table `0x2ae5b4`, and is there a dynamics block with more than `kCmpAmt`?

## 1. Answer

| Item | Result | Status |
|---|---|---|
| EQ routine (piano, synth) | the tone stack `0x1243F4` (module `0xC04438D8#2`): bass feed `A` and pole `a`, state variable mid band `B`, `C`, `D`, treble shelf `E`, `F`. Already ported and oracle verified; now wired (s3) | VERIFIED routine and words |
| EQ gain law | **`0.25 dB` per count on the cut side to 5 digits**, not the `0.250858 dB` ladder; the boost side is smaller: 14.77 dB at +60 (s2) | VERIFIED (words and routine) |
| Mid sweep | `B` (step) and `C` (damping) over the index; centre about `0.2 .. 6.8 kHz` at the firmware rate (s4); not the table `0x2f730c` | VERIFIED words; gain and joint law VERIFIED, opt-in (s9) |
| Organ unit | writes the **same 13 + 11 word values** to its own context (`0xC02BB2C4#1`); the organ runs a byte copy of `0x1243F4` at PNO `0x1250CF` ([organ-amp-copies](organ-amp-copies.md)) | words and routine VERIFIED |
| Synth unit | installs the 4-frame routine `0x124497` / `0x124E0B`; its words are the piano response at `2 F` (s8); words and rate not wired | VERIFIED words and install, open wiring |
| Table `0x2f730c` (18 x 128 `f32`) | **not the Amp EQ**: no row equals a mid word series (s5); form is a 3-set bank of `A, B, A', B', C, C'` rows over a 128 step index, sender `0x1be108` copies words | VERIFIED (negative), role open |
| Table `0x2ae5b4` (19 entries `10^((i-12)/20)`) | consumer still unknown; not the EQ gain (the EQ gain words are continuous in the count) | open |
| Compressor | one dynamics block (`0xC0441558#0`, routine `0x120630`), ARM words only from `kCmpAmt`; `kCmpResponse` re-sends constants with a plain-integer cell (**corrected: it moves the attack / release pairs with the Q16.16 cell**, [synth-knob-laws](synth-knob-laws.md) s2). Already wired as `FirmwareFx::compressor` | closed, see s6 |

## 2. Gain law (the TD-10 question)

The shelf word `F` (treble `c[-0x1B]`, bass `A` `c[-0x20]`, the same 13 words for both ids) gives the shelf's far gain `1 + F`: the routine's output gain is `G = (L - E) / 2` with `L = 1`, so the high shelf at Nyquist is `1 + F (1 - E) / (1 - E) = 1 + F`, and the bass feed at DC is `1 + A` (both asserted on the ported routine in `fx/fw_eq.rs` tests, 0.05 and 0.1 dB). In dB:

| counts | -60 | -45 | -30 | -15 | -1 | 1 | 15 | 30 | 45 | 60 |
|---|---|---|---|---|---|---|---|---|---|---|
| `20 log10(1 + F)` | -15.000 | -11.250 | -7.500 | -3.750 | -0.251 | 0.245 | 3.692 | 7.384 | 11.075 | 14.766 |
| engine (0.25 dB / count) | -15.00 | -11.25 | -7.50 | -3.75 | -0.25 | 0.25 | 3.75 | 7.50 | 11.25 | 15.00 |

The cut side is `0.25 dB` per count to five digits (`1 + F = 10^(c / 80)`), so `EQ_GAIN_DB_PER_COUNT = 0.25` is right and the ladder step `0.250858` is **not** what the EQ uses (it would give -15.05 dB at -60). The boost side is a different law: 0.058 dB low at +15, 0.234 dB low at +60 (the firmware boost is not `10^(c / 80)`). `EQ_GAIN_DB_PER_COUNT_LADDER` stays a named constant for the DSP ladder `DM 0xB05EB` that something else indexes.

## 3. Wiring

`FirmwareFx::eq` (`fx/fw_eq.rs`, `fw_eq_tables.rs`, `amp_eq.rs`): treble, bass, mid gain (counts = dB / 0.25) and mid index (nearest `EQ_FREQ_HZ` step) fill the tone stack context; the routine runs in place on two frames, so the layer gains **2 frames of latency**. Words: treble and bass from `fw_map` (13 points, linear between), mid from `fw_eq_tables` (gain at the default frequency: `B`, `C`, `D`; frequency at gain 0: `B`, `C`). Context constants: `k = 0.99078`, `L = 1.0` (`ASSUMED`, the oracle golden context holds both). LP24 / HP24 keep the Mid knob as resonance, so the mid band is neutral there. Added opt-in (D36); on by default since D173 (`FirmwareFx::DEFAULT` is `ALL`).

## 4. Mid sweep: the firmware centre against the display table

`B` rises from 0.02866 (index 0) to 0.8526 (127). Solving the recurrence's poles (`(1 - q)(1 - q (1 - B C)) + B^2 q = 0`, `q = z^-1`) and taking the peak of `|W / X|` at the **DSP frame rate** 43,402.34 Hz ([dsp-frame-rate](dsp-frame-rate.md)) gives 199, 204, 289, 431, 641, 951 Hz at indices 0, 1, 15, 31, 47, 63 against the display steps 200, 205, 291, 436, 652, 975 (within 2.5 %), then 1576, 2604, 4250, 6845 Hz at 79, 95, 111, 127 against 1700, 2800, 4700, 8000 (7 to 14 % low; a peaking band's own peak moves with its gain, so this is a bound, not a mismatch). The damping `C` falls from 0.70 to 0.46 over the sweep, so the band gets broader (pole radius 0.99 to 0.78): the engine's fixed `Q` (`EQ_MID_Q_IDX`) is wrong in kind. The engine runs the recurrence at its own rate, so the firmware's frequencies come out `fs / 43402` higher (1.106 at 48 kHz); the words are not rescaled.

## 5. The table `0x2f730c` is not the EQ

`bank0_CODE.bin` at `0x2f730c` (end `0x2f970c`, 9,216 bytes; exact v1.68 match at `0x2f76ac`, delta `+0x3a0`): `3 × 6 × 128` little-endian `f32` (512 bytes/row, 3,072 bytes/group), bounded by non-table values at row `-1` (`0x2f710c`, `-2.74 .. 28`) and the Q curve `0.1 .. 10.0` at row `18` (`0x2f970c`). Rows 0 .. 5 start `1.9496, 0.3493, 1.9440, 0.3437, 0.00933, 0.00940` and end (index 127) `1.0525, 0.2841, 1.0815, 0.3281, 0.654, 0.9927`; rows 6 .. 11 and 12 .. 17 repeat the pattern with other levels (`g1/g0 ≈ 1.93–2.00`, `g2/g0 ≈ 0.50–0.52` on `A, B, A', B'` at `i=0`, `C/C' ≈ 1.0`). The captured mid words do not match any row at any index (closest relative error 0.4 to 9 % for `C` against rows 7 and 9, 4 to 67 % for `B` against rows 5, 11, 17, and two orders of magnitude for the third word against row 10), the shapes differ (the table's `C` rows start at 0.0093, the captured `B` at 0.0287), and the same word series are written by the ids of the organ, piano and synth units with their own captured values. The three 6-row sets read as three biquad stage sets of one swept filter (`ASSUMED`), not the EQ.

**Verified indexing ([oq21-oq36-verification](oq21-oq36-verification.md), D344):** `0xC02F730C` has a single literal pool reference in v1.66 `bank0_CODE.bin` at `0xC01BF094`, loaded by `0xC01BF3CC` inside `0xC01BE108` (whose own single literal pool reference is `0xC01EEBBC`). `0xC01BE108` switches on `[r0 + 0x1C8]` to store 6 row-base pointers at `[sp+0x1C, 0x20, 0x18, 0x14, 0x10, 0x0C]`: `1` → rows `0..5` (`0xC02F730C..`), `0`/default → rows `6..11` (`0xC02F7F0C..`), `2` → rows `12..17` (`0xC02F8B0C..`), then linearly interpolates adjacent entries at byte offset `sb` (`4 * idx`) in `0xC01BE4A8..0xC01BE4FC`. The stage gain table at `0x2ae5b4` (19 `f32`, 76 bytes, `10^((i-12)/20)`, max abs error `9.238e-7`) matches v1.68 verbatim at `0x2ae91c` (`+0x368`) and has 0 literal pool hits in v1.66. The caller of `0xC01BE108`, the DSP stage that reads what it sends and the consumer of `0x2ae5b4` remain open.

**Destinations (2026-12-22, `tools/arm_biquad_bank_dest.py`, harness boot of v1.66).** After the 128 step loop `0xC01BE108` sends two 129 word tables, for object index `0..5`, to three cores named by the record arrays `0xC054A468` and `0xC054A588` (`VERIFIED`, code and run):

| Chip and core | DM of table 0, object 0 | DM of table 1, object 0 | Step per object |
|---|---|---|---|
| PNO core 2 | `0xB1CCE` | `0xB1D4F` | `0x306` |
| ORG core 1 | `0xB1CCE` | `0xB1D4F` | `0x306` |
| ORG core 2 | `0xB1CCE` | `0xB1D4F` | `0x306` |

The comm to chip order is the `EMPIRICAL` one of [arm-param-messages](arm-param-messages.md) s3. No destination is on the FX chip or on PNO core 1, where the Amp `LP24` / `HP24` runs (FX cores for piano and synth units, PNO core 1 `0x125261` for the organ, [organ-amp-copies](organ-amp-copies.md)). So `0x2f730c` is **not** the source of the `LP24` / `HP24` words. Those come from `kAmpMidFreq` and `kAmpMid`, are ported (`fx/fw_lp24.rs`) and are verified against the FX chip oracle (D181, D188, D193; Mid settings 0.0018 dB, D234).

## 6. Compressor

Findings checked again against the code: the ARM writes the compressor words only for `kCmpAmt` (threshold `-36 v / 127`, makeup `1 + 5.72 (v / 127)^2`); `kCmpResponse` re-sends the attack `(0.102071, 1.0)` and release `(4.607e-4, 0.04)` pairs for both values ([fx-reverb-leslie](fx-reverb-leslie.md) s4), so it selects nothing on the FX core **(superseded: with the Q16.16 cell it writes both pairs, [fx-m5-m6-table](fx-m5-m6-table.md) s2, D362)**. There is one dynamics block (module `0xC0441558#0`, routine `0x120630`, gain computer ported as `FwCompressor`); `0xC0441558#4` (runs 13, 14) is the Fx2 types 8, 9 and feedback fx types 2, 3 routine pair, not a second compressor. `FirmwareFx::compressor` already uses these words; a test (`tests_fw_eq_chain.rs`) pins that the firmware path gives bit-identical output for `comp_fast` false and true **only while `--fx-compressor-response` is off (the default); with it on, `comp_fast` selects the Q16.16 attack / release words and the two renders differ (D362)**. The engine path keeps its `comp_fast` meaning (1.5 ms / 12 ms attack), which the firmware does not have. Still `ASSUMED`: the slope word (`0.05`, [fx-contexts](fx-contexts.md) s7), the log gain scale and the enable path, so the compressor stays opt-in.

## 7. Hardware comparison

No clip in `.reference/` isolates an Amp EQ setting (the video presets use the EQ at or near default), so no end-to-end level or frequency check against hardware was possible; `tools/emu_vs_hw.py` has nothing to score. D173 turned the switch on by default from the program ranking, not from an EQ clip.

## 8. Two routines, unit installs and the live compare

Added 2026-12-22.

**Installs** (`python tools/fx_tone_rows.py rows target/bulk`, ARM boot message scripts, v1.66, VERIFIED):

| Core | 4-frame routine | 2-frame routine | Unit contexts by treble pole |
|---|---|---|---|
| FX core 1 | `0x124E0B` x 3 | `0x124D68` x 2 | 3 synth, 2 piano |
| FX core 2 | `0x124497` x 3 | `0x1243F4` x 2 | 3 synth, 2 piano |
| PNO core 1 (organ) | none | `0x1250CF` x 2 | 2 with the piano pole |

So the three synth Amp units run the 4-frame routine and the piano and organ units the 2-frame one. The script pairs install rows with contexts by count and address order; it does not read a unit id.

**The two routines differ.** Both shelve the bass and run the same mid band and treble shelf. The 4-frame one takes the previous sample from the bass-shelved signal, the 2-frame one from the raw input, so they agree to the port's float accuracy when bass or mid is neutral and differ by more than 0.3 dB when both are set (`fx/fw_eq.rs` test `the_four_frame_stack_agrees_with_the_two_frame_one_until_bass_and_mid_meet`). The 4-frame routine also needs the output level words `c[-0x13] = (L - E) / 2`, `c[-0x12] = (L - F) / 2`.

**Live compare** (`tools/fx_vs_oracle.py --only EQ2-S0 .. EQ4-S6`, rows in `data/fx-vs-oracle.csv`; 7 settings of bass, mid, treble and mid index, 4 stimuli):

| Routine | Cases | Lag (frames) | Null depth (dB) | Level delta (dB) | Status |
|---|---|---|---|---|---|
| 2-frame `0x124D68` | 28 | 0 | -166 .. -138 | 0.00 | match |
| 4-frame `0x124E0B` | 28 | -4 | -167 .. -137 | 0.00 | match |

The live pass is 4 frames and the 2-frame routine filters only the first two, so its native side does the same (`fx_live_native eq`). The compare uses the piano unit's words for both routines: it proves the two ports, not the synth unit's words.

**Synth words run at `2 F`** (`python tools/fx_tone_rows.py rate`, worst response error over 11 frequencies, dB):

| Knob at +60 / -60 | synth words at `2 F` against piano words at `F` | synth words at `F` against piano words at `F` |
|---|---|---|
| bass | 0.13 / 0.15 | 3.99 / 4.15 |
| treble | 0.14 / 0.14 | 4.11 / 4.16 |
| mid | 0.23 / 1.08 | 6.99 / 7.26 |

The synth words are the piano response designed for `2 F = 86,804.69 Hz`, which fits the synth stages running at `2 F` (D276).

**What this means for the chain** (`python tools/fx_tone_rows.py chain`: worst error against the 4-frame routine with the synth words at `2 F`, taken as the synth unit; chain run at `F` with the piano words; computed from the recurrences, not from a synth unit oracle run):

| bass, mid, treble counts | 2-frame routine (default) | 4-frame routine |
|---|---|---|
| 60, 60, 0 | 2.22 | 0.18 |
| -60, -60, 0 | 17.84 | 0.93 |
| 60, -60, 0 | 5.08 | 1.19 |
| -60, 60, 0 | 3.62 | 0.38 |
| 60, 60, 60 | 2.26 | 0.22 |

`--eq-unit-calls` (`FirmwareFx::eq_unit_calls`, off by default, D22) runs the 4-frame routine on the synth layer chains and the 2-frame routine elsewhere. It does not wire the synth words or the `2 F` rate.

## 9. Word laws (full ARM capture)

Added 2026-12-22. `tools/fx_eq_capture.py --units 4` (piano unit, v1.66) wrote 1,697 rows: treble, bass and mid at every count, the mid frequency at every index, and a 4 x 4 grid of mid gain by frequency.

With `c` the knob count, `F0 = 10^(c/80) - 1` and the gain-0 mid words `Bf`, `Cf` of the frequency index:

| Word | Boost or 0 (`c >= 0`) | Cut (`c < 0`, `Fb = 10^(-c/80) - 1`) |
|---|---|---|
| shelf gain `F`, `A` | `10^(c 63 / (64 80)) - 1` | `F0` |
| treble pole `E`, `p = -E(0)` | `E(0)` | `-(p + k) / (1 + k)`, `k = Fb (1 + p) / 2` |
| bass pole `a` | `a(0)` | `a(0) (1 + Fb) / (1 + Fb a(0) / 2)` |
| mid `B` | `Bf` | `r Bf` |
| mid `C` | `Cf` | `r Cf / G`, `G = 1 + F`, `r = 1 / sqrt(1 + Bf Cf (1/G - 1))` |
| mid `D` | `F C` | `F C` |

A cut is the inverse filter of the boost shape. The boost gain per count is `63 / 64` of the cut gain, which gives the -0.234 dB at +60 of s2.

`python tools/fx_eq_law.py eq-capture.csv` compares the port's install words with the capture (worst relative difference):

| Sweep | Default words (13-point tables, product form) | `--eq-word-laws` |
|---|---|---|
| treble, bass gain `F`, `A` | 13.3 % | 0.25 % |
| mid gain at the default frequency | `B` 0.66 %, `C` 1.7 %, `D` 13.3 % | 0.26 % or less |
| mid frequency at gain 0 | `B` 0.66 %, `C` 1.04 % | `B` 0.35 %, `C` 1.04 % |
| gain x frequency grid | `B`, `C` 40 %, `D` 105 % | 0.14 % or less |
| mid band response over that grid | **12.5 dB** | 0.02 dB |

So the product form of mid gain and mid frequency is wrong for cuts, and for `D` on boosts. `--eq-word-laws` (`FirmwareFx::eq_word_laws`, `fx/fw_eq_words.rs`) takes the laws. It is off by default because it changes the default render (D22). Left: `Bf` and `Cf` are still interpolated between 12 table indices (no law found), and only the piano unit was captured.

## Implications

- The routine matters on synth layers: the 2-frame routine is up to 17.8 dB off the synth unit where bass and mid are both cut (s8). A default flip of `--eq-unit-calls` is the owner's call.
- TD-10: the EQ gain count to dB link is settled for the cut side (`0.25 dB`, VERIFIED words); keep `EQ_GAIN_DB_PER_COUNT`, do not switch to the ladder.
- The Amp EQ of the piano and organ units has a verified implementation path (`FirmwareFx::eq`), and the word laws of s9 close the joint mid setting. The default still uses the old words: a flip of `--eq-word-laws` is the owner's call.
- OQ21's table question splits: `0x2f730c` is a swept filter bank of the PNO core 2 and ORG chips, not the EQ and not the Amp `LP24` / `HP24`.

## Follow-ups

1. Done (s9). Left: a law for `Bf`, `Cf` over the frequency index, or a full 128 step capture loaded at run time.
2. The synth unit's rate (the organ's routine and word layout are settled, [organ-amp-copies](organ-amp-copies.md)).
3. Find the PNO core 2 / ORG stage that reads the two tables built from `0x2f730c` (s5), and the consumer of `0x2ae5b4`.
4. A hardware clip with a boosted mid or treble to score `FirmwareFx::eq`.
5. Follow-up 2's rate is answered (s8: `2 F`); left: wire the synth unit's own words.
