# The 25 dB organ to piano spread: what accounts for it today (OQ86)

- **Checked:** 2026-12-23
- **Sources:** no new run or recording. Recorded figures of [piano-receiver-scale](piano-receiver-scale.md) s6.3 (D49), [organ-fx1-bus](organ-fx1-bus.md), [fx1-stage-gains](fx1-stage-gains.md), [piano-optin-consumer-scales](piano-optin-consumer-scales.md), [organ-piano-video-level](organ-piano-video-level.md) and [organ-level-hw-guard.json](data/organ-level-hw-guard.json). The arithmetic of s2 is pinned by `level_chain.rs::doc_check_the_d49_spread_budget`.
- **Question:** the ROADMAP still carries "about 25 dB unexplained under the common path". Is that still the state, and what is left of OQ86 that firmware and the LLE can answer?

No default, engine path or `render_hash` changed.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The 25 dB is not the current figure.** It was read on D49's chains, which lacked the organ word 1.3, the piano hold gain, the FX1 SMP words and the muting of the second voice | VERIFIED stages (s2) |
| 2 | With those stages the D49 clips read **18.9 dB** apart, down from 25.85 | organ: arithmetic on D49; piano: s7 render plus the FX1 words |
| 3 | With today's build over three videos, the firmware organ and piano pair reads the organ **0.1 to 6.7 dB** under the hardware balance (mean over clips) | EMPIRICAL (organ-fx1-bus s5.2) |
| 4 | The spread depends on the clip: about 14 dB on `B3 Chords n Solo`, about 6.5 dB on `Vintage Vox J3`, -6.7 dB as the Part A mean | EMPIRICAL, derived (s3) |
| 5 | No further FX1, fader, master or DAC factor has been found so far on the two paths; the rotary path is not traced ([organ-fx1-bus](organ-fx1-bus.md) s5.3). What remains differs by clip | reading of 2 to 4 |

## 2. The D49 reading, stage by stage

D49 read, emulator minus hardware: organ chain B3 -15.4, Vox -14.0; piano chain `Velvet Grand` +12.3 (velocity 100), +10.0 (velocity 88). Spread of the means: **25.85 dB**.

| Stage found since | Organ | Piano | Source | Tag |
|---|---|---|---|---|
| Second organ chain word 1.3 | +2.28 dB | | D189 | VERIFIED |
| Hold gain, muted second voice and hold decay, as rendered on this clip (chain + `--piano-slew-fw`): -14.5 (velocity 100), -13.0 (88) | | -13.75 dB | [piano-receiver-scale](piano-receiver-scale.md) s7 | EMPIRICAL (render) |
| FX1 SMP bus `1.14 x 2.5` | | +9.10 dB | D475 | VERIFIED |
| **Total** | **+2.28 dB** | **-4.65 dB** | | |

Spread left on the same clips: `25.85 - 2.28 - 4.65` = **18.92 dB**.

The SMP receive side and the master scale are inside this table: the SMP words are taken to reach FX core 1 at unity transport (ASSUMED, as in `level_chain.rs`; [piano-receiver-scale](piano-receiver-scale.md)), the bus gain is the row above, and the master word 0.1866 and the DAC doubling were already in both D49 chains.

**Do not use the single-note ratio here.** At the onset of one `Velvet Grand` C4 the hold gain and the muted voice are -13.2 and -6.0 dB (words 0.4506 and 0.4454 of [piano-downstream-level](piano-downstream-level.md) s1). Applying that ratio to whole clips is ASSUMED: it gives 13.5 dB, which the s7 render contradicts by 5.4 dB.

The s7 render has the slew on. Today's `--firmware-piano-chain` without it has the hold gain and the muted voice but no hold decay, and was not re-run on this clip.

## 3. The same clips today

This section uses today's opt-in chain without the slew, over all five Part A piano clips, so it is not comparable with s2: other organ clips, a five-clip piano mean instead of one `Velvet Grand` clip, and other builds. The difference between the two totals is not explained here. Part A organ rows are the `chain` candidate of the D334 guard data. The Part A piano mean is not stored; it follows from the pair figure of organ-fx1-bus s5.2 (-6.7) and the organ mean (-6.2): **+0.5 dB** (derived).

| Organ clip | `chain` minus hardware | Minus piano (+0.5) |
|---|---|---|
| `organ_b3` (`B3 Chords n Solo`, rotary on) | -13.4 | -13.9 |
| `organ_vox` | -6.0 | -6.5 |
| `organ_pipe` | -3.8 | -4.3 |
| `fx_amp` (Farfisa, ignores the level law) | -0.8 | -1.3 |
| `fx_reverb` (`B3 Old Forest`) | -7.0 | -7.5 |
| Mean of five | -6.2 | -6.7 |

`organ_vox` moved 5.7 dB more than the 1.3 word since D49. That part is not isolated here.

## 4. What is left open

| Item | Can firmware or the LLE answer it? |
|---|---|
| The B3 rotary clip: the native `chain` organ has no rotary drive level from the firmware, and the runs of organ-fx1-bus did not run the rotary stage (`+0x68` against `+0x70`) | Yes: needs the FIR and stage stand-ins in the firmware routing run |
| What unmutes FX1 records `10..14` | Yes: ARM trace |
| Which event sends the start-up volume word `DM(0xB6518)` | Yes: ARM trace (panel knob scan) |
| Native `chain` under the LLE lane on some B3 programs (D315) | Yes |
| Absolute level and the analog output stage | No: needs a recording at a known fader and volume |

## Implications

- The ROADMAP item keeps its box open, with the current figure in place of "25 dB unexplained".
- No default follows from this: the pair is still program dependent, and D22 asks for hardware evidence first.

## Follow-ups

1. The first row of s4: it is the largest single clip.
2. Re-run `emu_vs_hw.py` on the Part A piano clips with the FX1 words and store the per-clip numbers, replacing the derived +0.5.
