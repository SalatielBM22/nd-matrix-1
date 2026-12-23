---
# ns4-i0c8
title: 'Organ HF gap and OQ20 piano stage: attributed against the LLE, measurements named'
status: in-progress
type: task
priority: normal
created_at: 2026-12-20T18:03:37Z
updated_at: 2026-12-23T00:00:00Z
---

**Context**: The LLE parity census (PR 975) read the B3 LLE lane 40.5 dB under the native render in 2 to 8 kHz and OQ20 kept a stage of about 13 dB between the SMP gain words and the DAC open.

**Higher Goal**: The native organ and piano lanes follow the firmware lane and the hardware level, with every gap attributed to a stage or a named missing measurement.

## Acceptance Criteria
- [x] Census B3 high band reproduced (-40.6 dB) and attributed by stage ablation (`organ_hf_probe`): key click 16.9 dB, rack 21.7 dB with a matched preroll (21.8 and about 12 dB without), percussion and crosstalk the rest; bare native source within 0.2 dB (2 to 8 kHz) of the lane ([organ-hf-gap](../docs/research/organ-hf-gap.md), D345).
- [x] Opt-in `--organ-key-click on|off` with a test that fails without it; no default change, `render_hash` unchanged.
- [x] OQ20: LLE run of the real chain against native default / chain / slew-fw (default 10.8 dB over, slew-fw 8.3 dB under at the host); no 13 dB stage in the executed code up to the SMP bus tap stand-in (the firmware post-stage output is not measured until M3); measurements M1 to M3 written ([piano-oq20-lle-gap](../docs/research/piano-oq20-lle-gap.md), D346).
- [x] M2 (LLE at four velocities) and M3 (LLE without the SMP tap) taken: PR #992, [piano-oq20-lle-velocities](../docs/research/piano-oq20-lle-velocities.md), `tools/piano_oq20_velocities.py`.
- [ ] M1 (USB capture at four velocities on the keyboard) taken.

## Out of Scope
Any default flip (D22); the B3 clip drift against b3-leslie-dark; the FX rack in the LLE (ns4-xic0).

## Summary of Changes
Research notes, D345 and D346, OQ20 update, organ-engine s3.4, probe and flag.
