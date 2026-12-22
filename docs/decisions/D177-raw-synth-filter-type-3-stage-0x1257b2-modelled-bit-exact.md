### D177. Raw synth filter type 3 (stage `0x1257B2`) modelled bit-exact; opt-in `--synth-stage3`

- **Status:** proposed 2026-11-20
- **Decided by:** the task of the parent session ([synth-filter-t3](../research/synth-filter-t3.md)); owner to confirm. Renumber on merge if D177 is taken.
- **Context:** D121 found that raw `kFltType` 3 selects stage `0x1257B2` (61 of 988 filter-on factory layers), which the engine plays as `Lp12`. Earlier notes had only an impulse fit (four real poles) and no equations.
- **Decision:** (1) `tools/synth_filter_t3.py` models the stage word for word (coupled second order form, five states per lane, three 129 word tables); it equals `sharc-org` on 1840 of 1840 words. (2) `crates/nord-core/src/synth/fw_stage3.rs` ports it (`Stage3Coefs`, `FwStage3`) with generated tables and goldens (outputs within `2e-5`). (3) Opt-in `--synth-stage3` (`SynthLayer::fw_stage3`), active only on the strip chain for layers decoded with raw type 3 (`filter_raw3`). Defaults unchanged.
- **Why:** The stage is a peak / notch equalizer block with unit gain at DC and Nyquist, not a low pass; the `Lp12` stand-in is wrong in kind. No Part A clip carries raw type 3, so there is no clip evidence for a default flip (D22).
- **Alternatives:** Flip the default (rejected: no clip, cutoff unit ASSUMED). Keep the stand-in (rejected: model exists and is exact).
- **Impact:** `synth/fw_stage3*.rs`, `fw_filter.rs`, `render.rs`, `synth_params.rs`, `render_opts.rs`, spec `synth-engine.md` s4.1, ROADMAP 7b.6, OQ22; tests `tools/tests/test_synth_filter_t3.py`, `tests_strip.rs`.
