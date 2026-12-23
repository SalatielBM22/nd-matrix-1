---
# ns4-y6wg
title: 'Synth lane end to end: native versus LLE census once the LLE synth lane sounds'
status: todo
type: task
priority: high
created_at: 2026-12-20T13:35:07Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-tg1t
---

**Context**: Census row synth_*: Smooth Lead, Dance Lead and Boxxx give digital silence at every LLE stage (pno2 gets its 19.4k messages and the two key words at pass 1,357 and the release at 6,782, the output stays 0), while the native render peaks at -19.0, -21.4 and -15.2 dBFS. The standalone live link reaches a voice window peak of 0.45 for Smooth Lead (arm-dsp-live-link-synth), so the voice runs and the first missing step is where its channel record meets the lane tap. 263 of the 384 factory programs have a synth layer, and every native synth law (filter gain and P rows, ADR, FM, env law) has been checked only in isolation or against ORG oracle rows.

**Higher Goal**: A native-versus-LLE synth comparison exists for the default render path, so the synth flags of the parity audit (rows 2, 3, 6, 8, 12, 14, 15) can be ranked against the firmware, not only against 16 hardware clips.

**Acceptance Criteria**
- [ ] (partly done with the tap stand-in, D390: 181 of 187 programs compare, shape only) After the session on the LLE synth lane (id local_a6d36df4) lands, run python tools/lle_parity_census.py run --lane synth_smooth --lane synth_dance --lane synth_boxxx and collect; each row has host_audible true or a named first missing step.
- [ ] native minus LLE level and band gap recorded for the three programs, then for one program per filter type (LP12, LP24, Ladder24, BP, HP) and per oscillator family.
- [ ] Census note section 4 and the JSON updated.

**Out of Scope**: Making the synth lane audible (the other session's task); changing any synth default.

**Summary of Changes**: (fill when completed)

**2026-12-21 (ns4-lsl7):** [lle-silent-programs](../docs/research/lle-silent-programs.md): the existing `lle_engine_run --synth-tap --keep-boot-ports` makes 181 of 189 silent synth-layer programs audible, `--master-clock` 6 more; wiring an opt-in `NS4_LLE_SYNTH_TAP` into `lle_golden` (plus a census `tap` config) is the smallest step and belongs here.

**2026-12-21 (synth tap in the golden path, D390):** opt-in `NS4_LLE_SYNTH_TAP` in `lle_golden` (`golden/synth_tap.rs`, `World::synth_tap`, fingerprint part only when set, default digests unchanged) and a `tap` config in `tools/lle_program_census.py` (`--tap`, `--tap-only`, lane `pno2`), table by `tools/lle_synth_tap_census.py`. [lle-synth-tap-census](../docs/research/lle-synth-tap-census.md): 181 of the 187 `synth_tap` programs compare, 6 arpeggiator programs stay silent (no Master Clock feed in `lle_golden`). The unity-gain tap is not a level claim: lane minus native held RMS median +14.2 dB (5th to 95th percentile -5.9 to +32.5), Spearman 0.11 against the native level. Still open here: the synth gain path (OQ70), the `lle_golden` Master Clock feed, one program per filter type with the real gain path.

**2026-12-21 (Master Clock in the golden path, D445):** opt-in `NS4_LLE_MASTER_CLOCK` sounds the six arpeggiator programs D390 left silent ([lle-arp-census](../docs/research/lle-arp-census.md)). With the replayed boot log their step runs at 120 BPM (OQ87).

2026-12-23: the full-sound census ([native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) and its CSV) records level and band gaps for Smooth Lead and Dance Lead (Boxxx only without its piano). Remaining: the breakdown per filter type and oscillator family, the real synth gain path (OQ70), and census note s4 with its JSON.
