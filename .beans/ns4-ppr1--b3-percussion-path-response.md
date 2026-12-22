---
# ns4-ppr1
title: 'B3 percussion weights option follows the processor path response'
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:00:00Z
updated_at: 2026-12-22T17:00:00Z
---

## Context
`--b3-percussion-weights on` put the percussion word in place of the 4' weight inside the dry sum. The processor runs the percussion window through its own path, with a response per ring word, outside the dry gain.

## Higher Goal
The opt-in native percussion matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Response of the 79 ring words measured on the bit exact processor and committed as numbers
- [x] Partial outside the dry dip, with the firmware level words
- [x] Within 0.64 dB of the processor stage (with the firmware envelope)
- [x] Defaults and `render_hash` unchanged

## Out of Scope
Making it the default; saturation above weight 0.08; Poly percussion.

## Summary of Changes
`organ/b3_perc_response.rs`, `b3_bass_fw/perc_response_oracle.rs`, `b3-perc-response.csv`, `b3_weights.rs`, `b3_perc_weights.rs`; D1189.
