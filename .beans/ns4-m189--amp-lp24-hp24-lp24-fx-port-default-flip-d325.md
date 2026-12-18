---
# ns4-m189
title: Amp LP24 / HP24 (lp24 FX port) default flip (D325)
status: completed
type: task
priority: normal
created_at: 2026-12-18T05:23:36Z
updated_at: 2026-12-18T06:30:00Z
---

## Context
The `lp24` FX port (state variable pair `0x124EFA`, D188) was opt-in. D234 verified the Mid / Mid Freq mappings (26 of 26 programs, 0.0018 dB against the oracle) and D314 the rate scale. The owner approved the flip in chat (2026-12-18).

## Higher Goal
The core sound matches the LLE (firmware): LP24 / HP24 amp layers run the firmware filter pair.

## Acceptance Criteria
- [x] `FirmwareFx::ALL` (so `PARITY` and `DEFAULT`) has `lp24` on; `--legacy-lp24` opts out and reproduces the old render (`lp24 = false` is the old path)
- [x] `--legacy-fx-ports`, `--legacy-mod2`, `--legacy-all` keep it off; `program_sweep` accepts `--legacy-lp24`
- [x] D325 recorded (Context, Decision, Why, Alternatives, Impact, Status, Decided by); effects spec, default-flip-audit, firmware-flag-audit, ROADMAP updated
- [x] `golden_render` re-baselined: only segment `fx` changes
- [x] Tests that fail without the change; all checks of AGENTS.md green on the CI toolchain 1.100.0

## Out of Scope
An LP24 / HP24 hardware clip; a GUI port checkbox for `lp24` (no port list entry exists); other flips (#935 Env To Pitch).

## Summary of Changes
`lp24` on in `FirmwareFx::ALL`; `--legacy-lp24` in `render_opts.rs`, `sweep_flags.rs`; `apply_to` writes the field like `compressor_row`; golden `fx` segment (RMS 0.226648 to 0.216139) and whole hash re-baselined; 22 of 384 factory programs change (largest `Unclocked Pad` +5.46 dB). D325.
