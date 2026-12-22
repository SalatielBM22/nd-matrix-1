---
# ns4-sy1i
title: 'SY: one interrupt per pass and the pitch link by default in the LLE'
status: in-progress
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
One SY audio interrupt renders two 43,402 Hz frames ([sy-pitch-sport3](../docs/research/sy-pitch-sport3.md), D1149), but the LLE runs two interrupts per pass. So whatever the SY counts per interrupt (envelope and gain slewing) runs twice as fast as that reading of the hardware. The fitted pitch entry (half the real one) hides it in pitch.

## Higher Goal
The LLE is the oracle for the native core: its default must run the SY at the hardware rate.

## What the flip touches

| Area | Today | Problem at one interrupt per pass |
|---|---|---|
| SY node output (`live_sy.rs`, `sy_slots.rs`) | reads the plain slice only, one frame per interrupt | half the frames on the default routing, golden and `sharc-live`. **Blocker** |
| Interrupt count (`lle_system::SY_ISRS`) | one constant for SY and SMP | split; SMP stays at 2 |
| ARM message pacing (D205, D275, D283) | 1 pair per interrupt, switch at feed 200 | the queue drains half as fast per pass |
| Stand-in entry (`standin_entry_for_key`) | half the firmware value | must be `FPACK(word(key))` |
| Pitch link | inside `fw_route`, needs `--fx-routing firmware` | the default run has no link |
| Callers | golden world, `lle_engine_run`, `pass_sched/isr.rs`, `sharc-live --isrs`, `smp_stream` | each takes the new count and entry |

## Plan

1. **Baseline (no code).** Build the documented `sy-key` inputs (`eeprom-sample.bin` of "Acoustic Guitar", the Carina sample) so the SY image tests pass on `main`; today `without_the_entry_the_voice_is_a_dc_level` fails with substitute inputs. Record output digests, stream position after N ticks, envelope timing, note-on latency, the D205 voice census and SY steps per pass.
2. **PR 1, no default change: tap both frames.** The SY node emits the plain frame and the unpacked packed frame (`+0x28`) when it runs one interrupt per pass. Verify the packed layout for layers B and C on the oracle.
3. **PR 2, the flip.**
   - SY one interrupt per pass; `SY_ISRS` split from SMP.
   - Link on whenever SY and the three synth cores are loaded, moved out of `fw_route` (it is a serial DMA of the hardware, not FX routing). Stand-in entry, at the full value, only without the synth cores (golden `sy-key`).
   - Opt-out `--legacy-sy-two-isrs` restores today bit for bit (keeps the half entry for that mode).
   - Pacing decided by the census: 2 pairs per interrupt, or 1 with the longer latency.
   - Re-baseline the local pins; decision file; specs; `lle-assumptions-audit` A07.

## Progress
- [x] Step 1, baseline: [sy-pitch-sport3](../docs/research/sy-pitch-sport3.md) section 7. Not measured: release timing, the D205 census (both belong to step 3).
- [x] Step 2, PR 1: the node taps both frames at one interrupt per pass; layers A, B, C and both channels checked on the oracle.
- [x] Step 3, PR 2: the flip ([sy-pitch-sport3](../docs/research/sy-pitch-sport3.md) section 8). Pacing: 2 pairs per interrupt, switch at feed 100.

## Acceptance Criteria
- [x] Stream position after N ticks equals the baseline (golden `sy-key`; the all-chip engine starts 2 frames earlier, the stand-in message is gone)
- [x] Default routing output matches the legacy output sample for sample, apart from the packed frame's lost low bit and envelope timing (programs with a shifted layer octave or several sample layers differ by design: they now get their own pitch entry)
- [ ] Envelope and slew times are twice the legacy times and match the oracle's per-interrupt count at 21,701 Hz. **Not verified:** legacy and new output are equal through note on and note off of the programs run, so none of them exercises a per-interrupt ramp; the ramp words were not compared with the oracle
- [x] Voice census still 10 of 10; boot messages all delivered before the first note (the FIFO is ordered and the note is not later); note-on latency not worse
- [x] The opt-out reproduces the old digests
- [x] `fw_route` runs and default runs write the same table entries
- [ ] All AGENTS.md checks, and the SY image tests with local images (three image tests were failing before this work and still do: two `sy_key_*` of `sample_layer_gate.rs`, and `without_the_entry_the_voice_is_a_dc_level`)

## Out of Scope
- SMP interrupt count. Its tap also skips the second TDM slot of the ring half (D200), so it may render two frames too; that needs its own oracle check.
- Making `--fx-routing firmware` the default.
- Native engine changes. A search of `nord-core` found no time constant derived from the SY interrupt rate.

## Summary of Changes
Baseline, PR 1 and the flip are done. The SY runs one interrupt per pass and the voice cores' pitch link is on by default; `--legacy-sy-two-isrs` restores the previous run bit for bit. It also turned out that the firmware routing had been dropping every other SY frame, and that the stand-in entry ignored the layer octave and the second and third layer. Open: the two unticked criteria.
