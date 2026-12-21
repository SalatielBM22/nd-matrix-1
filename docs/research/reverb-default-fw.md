# Native firmware reverb against the oracle, and the default flip (D410, flipped)

- **Checked:** 2026-12-21.
- **Sources:** PR #1000 note `lle-reverb-compare.md` (firmware oracle vs native FDN, impulse / chord / burst at 48 kHz), `fx/fw_rvbm.rs` (`FwReverbMulti`, word for word equal to the sharc-fx oracle, `tests_fw_rvbm_golden.rs`, `tests_fw_rvbm_long.rs`), `crates/nord-tools/src/reverb_default_check.rs` and `bin/reverb_default_ab.rs` (this change), `tools/synth_validate.py` (17 clips), `bin/program_sweep.rs` (384 programs), [fx-defaults-flip](fx-defaults-flip.md) (boot word `kRvbAmt` 38, D308), [lle-program-reverb](lle-program-reverb.md) s6 (D349). No hardware reverb tail clip exists locally.
- **Question:** The owner decided on 2026-12-21 that the native reverb follows the firmware. What is the smallest change that makes the render do that, and does it pass the D22 / D136 guard?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. What was wrong, and what is missing

The default chain (`FirmwareFx::PARITY`, D173) has both reverb ports off, so every program runs the engine FDN (`reverb.rs`: 4 delays `[1399, 1747, 2113, 2551]`, one-pole damping). PR #1000 measured the gap (impulse, mix 1.0, 48 kHz): Hall / Cathedral tail 3.4 s / 8.0 s damped against a flat 1.2 s, first echo 2.4 to 4.8 times too early, wet 7.5 to 9.7 dB too loud at mix 1.0 and 15.0 to 15.7 dB at mix 0.299, stereo width 0.75 against 0.87 to 1.00.

`FwReverbMulti` already covers every type (`TYPES = [2..=11]`: Booth 2/3, Room 4/5, Stage 6/7, Hall 8/9, Cathedral 10/11, colours Normal / Dark / Bright; type 6 on the words derived from type 7) and `FwReverb` the Spring types 0 and 1, so no routine is missing. Two things were missing in the chain:

| Gap | Evidence | Change in this PR |
|---|---|---|
| The routine ran once per 48 kHz host frame, not per DSP frame of `F = 43,402.34 Hz` | Hall first echo 180.0 ms against 199.0 ms of the oracle in real seconds, T60 1.20 s against 1.33 s (ratio 1.106, VERIFIED `dsp-frame-rate.md`) | a second `RateMatch` (`fw_rate_match_rvb`) around `FwReverb` / `FwReverbMulti`, switched with `set_fx_rate_match` (`--legacy-fx-rate`); affects every reverb render now that the firmware reverb is the default |
| Ports off by default, bare layer at `reverb_mix = 0.15` | `FirmwareFx::DEFAULT = PARITY`; ARM boot word `kRvbAmt` 38 = 0.29921 (VERIFIED, D308) | **flipped in this change** (s3): `DEFAULT = ALL`, `--legacy-reverb` / `--engine-reverb` opt-out, `reverb_mix` 38 / 127, golden `engine` and `fx` re-baselined, `apply_to` writes the reverb ports |

The delays of the routine are in DSP frames (line lengths from the firmware), so the rate match is required for the stated tolerances: without it the first echo is 9.6 % early.

## 2. Measured against the oracle (`reverb_default_ab`)

`cargo run --release -p nord-tools --bin reverb_default_ab -- --mix 1.0` renders the unit impulse (`2^18` frames, host 48 kHz) through the chain with the firmware reverb ports on, through the engine FDN and through `FwReverbMulti` at `F`, wet part from frame 400. Mix 1.0 is `kRvbAmt` 127 (dry word 0).

| Type | Path | T60 (s) | bands 60-250 / 250-500 / 500-1k / 1-2k / 2-4k / 4-8k (s) | echo (ms) | wet (dB) | width |
|---|---|---:|---|---:|---:|---:|
| Booth | firmware chain | 0.61 | 0.64 0.66 0.59 0.61 0.61 0.60 | 90.4 | -20.0 | 0.868 |
| Booth | oracle | 0.61 | 0.64 0.66 0.59 0.61 0.61 0.60 | 89.6 | -19.5 | 0.868 |
| Room | firmware chain | 0.83 | 0.76 0.88 0.81 0.79 0.81 0.80 | 113.9 | -18.1 | 0.961 |
| Room | oracle | 0.83 | 0.76 0.88 0.81 0.79 0.81 0.80 | 113.1 | -17.6 | 0.960 |
| Stage | firmware chain | 0.98 | 0.95 0.95 0.99 1.01 0.98 1.01 | 113.4 | -17.7 | 0.875 |
| Stage | oracle | 0.99 | 0.94 0.95 0.99 1.01 0.98 1.01 | 112.5 | -17.2 | 0.876 |
| Hall | firmware chain | 1.33 | 1.33 1.30 1.38 1.28 1.32 1.31 | 199.8 | -18.8 | 0.976 |
| Hall | oracle | 1.33 | 1.33 1.30 1.39 1.28 1.32 1.31 | 199.0 | -18.3 | 0.975 |
| Cathedral | firmware chain | 1.32 | 1.33 1.30 1.36 1.27 1.31 1.31 | 279.8 | -18.9 | 0.978 |
| Cathedral | oracle | 1.31 | 1.33 1.30 1.36 1.27 1.31 1.31 | 278.9 | -18.4 | 0.977 |
| Hall | engine FDN | 3.44 | 4.64 4.50 3.96 3.17 2.05 1.09 | 59.9 | -10.5 | 0.754 |
| Cathedral | engine FDN | 7.90 | 9.62 9.36 8.34 5.98 3.51 1.61 | 77.4 | -9.9 | 0.753 |

The variation types (3, 5, 7, 9, 11) match the same way (`reverb_default_check` tests all ten).

**Tolerances (proposed, EMPIRICAL margins of the converter and the 4-frame latency):** T60 within 10 % (whole; 15 % per octave band), first echo within 5 %, wet level within 1 dB, width within 0.08. Measured worst case over the 10 types (rounded table values): T60 1.1 %, echo 1.0 %, wet 0.5 dB, width 0.003. The engine FDN misses T60 by 160 % (Hall) and 500 % (Cathedral) and the first echo by 70 % to 72 %.

At the bare-layer amount (`mix = 0.29921`, `kRvbAmt` 38) the firmware chain's wet is -34.1 to -36.4 dB against -20.0 to -22.5 dB of the FDN: the 14 to 15 dB gap of PR #1000 is the firmware's own law (`x^2 (2 - x)`, `fw_map::reverb_send`). Listening pairs (held C major triad, 0.5 s gate, mix 0.299, one per type, engine FDN and firmware chain) are in `C:\tmp\reverb-default-listen` (not committed).

## 3. D22 / D136 guard on the flip (re-run 2026-12-21 on the merged head (second run after D380 and #1020 / #1022: same result), after the last code edit)

Flip build = `claude/core-reverb-flip-d410` (this change on `origin/main` at PR #1000 and D363). Old = the same build with `--legacy-reverb`. The first run of this section (before D363 and #1000) gave +0.039 / `sine_pluck` +0.59; the owner approved the flip on that result ("pode fazer flip", 2026-12-21), so a result no worse than it passes.

**17 clips (`tools/synth_validate.py run --variants strip+st+tbl`, 11 Part A clips with the program FX chain, 6 Audible Genius clips rendered by `ag_synth`, which has no FX chain; audio in `C:\tmp\reverb-flip-guard`, not committed):** mean gap score (lower is better)

| Variant | old (engine FDN) | new (firmware reverb) | change |
|---|---:|---:|---:|
| `strip+st+tbl`, 5-band score (the approved metric) | 3.481 | 3.514 | +0.033 (worse; bar +0.039) |
| `strip+st+tbl`, 6-band (air added) | 4.349 | 4.377 | +0.028 |
| `legacy` (synth chain), 5-band | 6.029 | 5.743 | -0.286 (better) |

Per clip for `strip+st+tbl` (old to new): `sine_pluck` 7.69 to 8.28 (**+0.59**, presence deficit -26.8 to -28.4 dB in both builds), `lead_smooth` +0.05, `sci_fi_80s` +0.03, `pad_silk` +0.02 (6-band +0.14), `lead_crunch` -0.01, `leaky_stabs` -0.06, `sweep_12db` -0.07; `mega_line`, `filter_bank`, `phat_3osc`, `horizon_whl` and the six `ag_*` clips unchanged (0.00). No clip other than `sine_pluck` loses more than 0.05; no clip grows by more than 3 dB in |presence| or |RMS| (`sine_pluck` presence +1.6 dB, the largest).

### 384-program sweep (`program_sweep --frames 96000`, flip build vs `--legacy-reverb`)

| Check | Old (FDN) | Flip (firmware) |
|---|---|---|
| Programs rendered | 384 | 384 |
| NaN / Inf | 0 | 0 |
| Silent | 0 (no new silence) | 0 |
| Peak > 1.0 | 0 | 0 (max peak 1.0) |

RMS change old to flip: 332 of 384 programs move by 0.1 dB or more, 19 by 1 dB or more, 2 by 3 dB or more (min -3.98 dB `Bank E/Sine Rain Pad`, max +1.75 dB `Bank E/Solo Flute`).

**Verdict:** no worse than the numbers the owner approved (mean +0.033 against +0.039, worst clip `sine_pluck` +0.59 equal, no other clip beyond +0.05, sweep clean), so the default is flipped (D410). `fw_reverb_predelay` (D355) only changes the pre-delay of the engine FDN and is unused by the firmware reverb, so it stays opt-in without a guard.

## 4. What the oracle comparison does and does not show

- `FwReverbMulti` is word for word equal to the sharc-fx oracle (the LLE's SHARC core) on 18 golden cases and 30,000-call runs; the chain with the firmware ports runs that routine, so T60, echo, level and width equal the routine's up to the converter (kernel ripple, 0.5 dB in the wet energy).
- A direct LLE render of the same impulse was **not** made: the LLE takes the host impulse only through the piano key path (`pno-key`), whose input is not a unit impulse. PR #1000's LLE rows (`NS4_LLE_BOOT_POOLS=1`: Hall tail 12.65 dB over control, width 1.43 and negative correlation) agree in sign and ordering with the oracle but were measured on a piano note, so they are cited, not reproduced.
- `sine_pluck` investigated (Bank A/Sine-Saw Plk Whl, `A:26 SHAPE SINE LP12`, 40 s hardware clip). The program's synth layers A, B and C all carry reverb type raw 4, colour 2, amount 0.307, switch on; the organ/piano slots (type 2, off) are not rendered. The new default path takes exactly that type and variation (the chain test covers all ten types against the oracle), so it is not a wrong-type error. Whole-clip RMS: hardware vs old FDN vs firmware chain are within 0.5 dB of each other (the firmware chain is 0.5 dB louder), so the level is not the problem either. The FFT band energy against the hardware (dB, old FDN / firmware chain): 100-500 Hz +1.1 / +1.6, 500-1500 Hz -4.6 / -4.6, 1.5-3 kHz -27.6 / -26.8, 3-8 kHz -10.4 / -9.2. In 1.5-3 kHz both are about 27 dB under the hardware: the dry synth lacks that energy (the `strip+st+tbl` variant already regresses this clip from -22.6 to -26.8 dB presence before the flip, see the old log), and the reverb tail is not the cause. The guard's +0.59 comes from a 1.6 dB window-based presence change, 0.5 dB brilliance, centroid and attack terms on a tail that is quieter and darker than the FDN's, in a band where the dry synth is already wrong. The same FFT bands move toward the hardware with the firmware chain. Verdict: not an error in the firmware reverb path; a synth-side presence deficit that the FDN's brighter tail partly masked. Not checked: the knob-to-`kRvbAmt` and model-to-type maps of this program stay ASSUMED, and `fw_reverb_predelay` (#1000) is not on main, so the firmware chain has no pre-delay yet; a hardware clip of an isolated tail would settle both. Smallest next step: fix the synth presence deficit (D22 territory), or take the owner exception (D142) and merge `claude/core-reverb-flip`.

## Implications

- The firmware reverb is the default (D410): all types, rate matched, within 1 % of the oracle, guard no worse than the owner-approved result.
- Open: `sine_pluck` stays 0.59 worse because of the dry-synth presence deficit at 1.5 to 3 kHz (not a reverb error); look at it (`Program/Bank A/Sine-Saw Plk Whl.ns4p`, its reverb type and knob from the `.ns4p`) with the oracle tail at its `kRvbAmt`: if the clip's reverb knob maps to a higher word than the port uses, fix the mapping and re-run the guard; if not, the owner can override the +0.039 mean explicitly (D136 allows an owner override, as D142 did).

## Follow-ups

- Hardware clip of an isolated Cathedral / Hall tail (closes model-to-type map and level between captured `kRvbAmt` points).
- Render-cost bench of seven firmware reverbs on the GUI path (`ns4 bench --gui`, TD-14): the rate match adds one converter per layer.
- The plugin `Reverb Mix` default follows the flip (0.2992, done in D410).
