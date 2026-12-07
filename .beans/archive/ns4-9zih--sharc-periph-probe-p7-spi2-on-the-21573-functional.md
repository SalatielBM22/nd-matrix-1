---
# ns4-9zih
title: SHARC periph probe P7 (SPI2) on the 21573 functional simulator
status: completed
type: task
priority: normal
created_at: 2026-12-04T16:20:40Z
updated_at: 2026-12-04T16:27:16Z
parent: ns4-4f1r
---

## Context
P7 was the one probe of PR 791 not run (no SPI module in the 21573 chip definition). CCES trial ends within days.

## Higher Goal
Close the CCES-only measurement list before the trial ends.

## Acceptance Criteria
- [x] P7 added to gen_periph_probe.py and run on 21573, dump saved
- [x] Compared with crates/nord-sharc spi2.rs; difference judged a simulator stub, model kept
- [x] Research note, inventory, README updated

## Out of Scope
Changing the SPI2 model; silicon measurements.

## Summary of Changes
SPI2 window reads constant 1, SPI0/1 read 0, writes ignored; recorded as open measurement.
