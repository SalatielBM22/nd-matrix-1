---
# ns4-tg1t
title: 'LLE parity census: bring the firmware lanes into the native core'
status: todo
type: epic
priority: high
created_at: 2026-12-20T13:35:06Z
updated_at: 2026-12-20T13:35:06Z
---

**Context**: [docs/research/lle-parity-census.md](docs/research/lle-parity-census.md) (2026-12-20) measures, per engine lane and FX slot, whether the LLE (the firmware's ARM and SHARC images, `crates/nord-lle`) produces audio for a held key, whether the native core is compared with it, and by how many dB and which bands they differ. Of 11 lanes run, 6 sound at the LLE host (organ B3, Vox only with the opt-in stand-ins, Farfisa, Pipe, piano on the SMP bus tap stand-in, sample layer A), 5 do not (3 synth programs, 2 sample B/C programs).

**Higher Goal**: everything the firmware does that is audible is validated against the LLE and brought into `crates/nord-core`, without a default change that lacks D22 evidence.

**Acceptance Criteria**
- [ ] Each child bean is completed or scrapped with a recorded reason.
- [ ] `python tools/lle_parity_census.py run --route` plus `collect` shows every lane of the table audible at the LLE host, or names its first missing step.
- [ ] The census document and `docs/research/data/lle-parity-census.json` are re-dated after the last child lands.

**Out of Scope**: default flips (D22 needs the owner and a hardware clip), firmware bytes in the repository (D20, D128), work owned by the sessions on the LLE synth lane and the native Boxxx kick.

**Summary of Changes**: see the census note, section 6.
