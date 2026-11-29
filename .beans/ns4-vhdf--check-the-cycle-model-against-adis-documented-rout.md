---
# ns4-vhdf
title: Check the cycle model against ADI's documented routine cycle counts
status: todo
type: task
priority: low
created_at: 2026-11-29T06:13:41Z
updated_at: 2026-11-29T06:13:41Z
parent: ns4-4f1r
---

**Context**: 66 libdsp assembly files in SHARC/lib/src/libdsp_src document cycle counts in their headers (for example a FIR: 1,484 cycles for 100 samples and 8 taps). Assemble the routine for ADSP-21489, run it on the simulator (EMUCLK) and on the Core model through the probe harness, and compare with the documented number. Related: docs/research/sharc-cycle-costs.md, bean ns4-f8ya (PR #756).

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [ ] at least five routines with different instruction mixes (FIR, biquad, FFT, dot product, copy) run on simulator and model
- [ ] documented, simulator and model cycle counts in one table in docs/research/sharc-cycle-costs.md
- [ ] result feeds the ns4-f8ya decision (does the simulator match ADI's published numbers)

**Out of Scope**: copying vendor source text into the repository (D20); routines the firmware does not use as a goal in themselves

**Summary of Changes**: (fill in on completion)

**Finding (2026-11-29)**: the documented counts are not hardware figures. The libdsp headers say "Measured for an ADSP-21469 using version 3.3.4.11 of the ADSP-214xx Family Simulator" and exclude silicon-anomaly workarounds, so they only show that the simulator has not changed since; they cannot confirm hardware timing. Priority lowered. The useful part is a consistency check of the 2.12.1 simulator against those counts (cheap once a call harness exists) and the slopes (cycles per element), which the model already gets right for straight loops.
