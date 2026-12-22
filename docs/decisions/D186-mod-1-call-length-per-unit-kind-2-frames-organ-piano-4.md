### D186. Mod 1 call length per unit kind (2 frames organ / piano, 4 frames synth): opt-in `--mod1-unit-calls`; default flip proposed

- **Status:** accepted (opt-in switch); the default flip is proposed.
- **Decided by:** the opt-in switch by the session working OQ38; the default flip is the owner's decision (not made).
- **Context:** OQ38 asked whether the running instrument calls the Mod 1 routines (RM, A-WAH, WAH, PUMP, A-PAN, TREM) with 2 or 4 frames; `mod1_rest_frames` was ASSUMED 2 and the oracle pass is 4.
- **Decision:** (1) `FirmwareFx::mod1_unit_calls` (`--mod1-unit-calls`), off by default, outside `PORT_NAMES`, merged by `merge_on`; when on, RM, A-WAH, WAH and PUMP use `LayerFxChain::mod1_unit_frames` (2 on engine chains 0 to 3, 4 on the synth chains 4 to 6). (2) `rank_groups` gets the subgroup `fx_mod1_unit_calls`; `firmware_options()` turns it on. (3) Proposed flip: make it part of the default.
- **Why:** the routine loops over a block-count word (1 block = 2 frames); the ARM writes 1 for organ and piano unit rows and 2 for synth rows (VERIFIED, [fx-mod1-call-count](../research/fx-mod1-call-count.md)). Pass structure per unit is ASSUMED.
- **Worse programs (re-run requirement):** 384 programs, [program-ranking-fx](../research/program-ranking-fx.md) s9: mean 2.12 to 2.12, 1 program more than 0.5 worse (Time Warp Saw 5.87 to 6.83), 0 better. The ranking sees almost nothing of this switch; no hardware clip for synth Mod 1.
- **Alternatives:** Keep 2 for all (rejected as a final answer: wrong for synth); 4 for all (wrong for organ and piano); flip now (not mine to decide).
- **Open:** calls per pass per unit, synth unit rate words, 2-frame A-PAN / TREM (`FwMod1Stage` hard 4), WAH / PUMP phase advance per call.
- **Impact:** `fx/{firmware_fx,firmware_fx_ports,modulation,mod}.rs`, `engine/mod.rs`, `render_opts*.rs`, `fx/tests_fw_mod1_unit_calls.rs`, `nord_tools::rank_groups`, `tools/fx_mod1_call_count.py`, spec `effects-and-routing.md`, OQ38, ROADMAP 7b.4.
