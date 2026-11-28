---
# ns4-3hga
title: 'Audit the fast synth engine against the factory synth programs'
status: completed
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
The owner reports that many synth sounds of the fast (HLE) engine still do not match the hardware, whose reference is the LLE of the firmware (ARM0 + SHARC). The SY1SY2 and SMP chips are not yet driven offline (another session). This task finds, from data and code only, where the fast synth can differ audibly.

## Higher Goal
Point the LLE work at the parameters that matter most for the 384 factory programs, and make the list reproducible from a bank path.

## Acceptance Criteria
- [x] Enumerate the synth parameters of the program format (`docs/research/synth-fast-engine-audit.md` section 2)
- [x] Scan every factory synth program: derived histogram per parameter value, programs and layers (`synth_usage`, 289 programs, 581 sounding layers; no bank data committed)
- [x] Classify the fast engine's handling per parameter value with file:line, provenance tag and pinning test (section 4)
- [x] Rank the gaps by programs x audibility and list for the top 20 what a fix needs (sections 5 and 6)
- [x] One bean per top-20 gap (below)
- [x] Small tested tool that regenerates the histogram from a bank path and returns early without the bank (`crates/nord-tools/src/bin/synth_usage.rs`, `synth_usage/`)
- [x] No behaviour change to the audio engine

## Out of Scope
Fixing any gap; per-program render comparisons; hardware recordings; the FX audit beyond the population weight (G31).

## Summary of Changes
Added `docs/research/synth-fast-engine-audit.md`, the `synth_usage` tool (facts per sounding layer, firmware fields the decoder drops read from the packed block, `.nsmp4` zone facts, 34 gap predicates with ranking) with unit tests and a bank test that returns early without the bank, and one bean per top-20 gap:

- `ns4-zyx9` G19 (rank 1)
- `ns4-dowg` G07 (rank 2)
- `ns4-5m4r` G01 (rank 3)
- `ns4-xc7h` G08 (rank 4)
- `ns4-o000` G10 (rank 5)
- `ns4-vkfv` G31 (rank 6)
- `ns4-om1b` G02 (rank 7)
- `ns4-jlyy` G21 (rank 8)
- `ns4-qtoo` G14 (rank 9)
- `ns4-96r4` G30 (rank 10)
- `ns4-xndm` G27 (rank 11)
- `ns4-ofef` G34 (rank 12)
- `ns4-gxha` G05 (rank 13)
- `ns4-zasz` G09 (rank 14)
- `ns4-9xuk` G26 (rank 15)
- `ns4-cog8` G24 (rank 16)
- `ns4-n9ny` G12 (rank 17)
- `ns4-80z4` G06 (rank 18)
- `ns4-dxud` G03 (rank 19)
- `ns4-9z13` G04 (rank 20)
