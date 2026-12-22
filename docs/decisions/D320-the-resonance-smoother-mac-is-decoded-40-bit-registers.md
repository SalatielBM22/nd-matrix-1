### D320. The resonance smoother MAC is decoded: 40-bit registers, truncating store, half-even `FIX`; native equals the oracle bit for bit

- **Status:** accepted 2026-12-17 (renumber on merge). Supersedes the EMPIRICAL rounding form of D317 (3); D317 stays accepted for the rest.
- **Decided by:** the task of the parent session; evidence [synth-res-mac](../research/synth-res-mac.md). Owner keeps the default.
- **Context:** D317 ported `w <- 0.995 w + 0.005 target` with an EMPIRICAL rounding (exact sum, one truncation, 1.9e-6 index off) and left the MAC undecoded.
- **Decision:** (1) The listing `0x1260BC..0x1261CC` is `F0 = F0 * F12`, `F1 = F1 * F14`, `F0 = F0 + F1`, store; `R12 = 0x3F7EB852`, `R14 = 0x3BA3D70A`. The word is strip word 9 (D317 wrote 10). (2) Registers are 40-bit (32-bit significand, nearest even), the store truncates; `W28 = round_half_even(rn32(w9 + 0.5) 2^31)`. (3) `ResonanceSmoother` implements exactly this (`round_register`, `trunc_f32`, `fix_half_even`); `tools/synth_filter_links.py` mirrors it with `Fraction`s and `res-step` records word 9. The constants are VERIFIED. (4) Still opt-in; no default changes.
- **Why:** the firmware is the only oracle; the decoded form removes the last numeric difference of the smoother (0 of 1800 words differ).
- **Alternatives:** keep the EMPIRICAL form (rejected: it differed from the oracle on some passes and it hides the register width that every other float MAC of the pass shares).
- **Impact:** `synth/fw_res_smoother.rs` (+ tests), `tools/synth_filter_links.py` + test, `docs/research/data/synth-res-step.csv` (columns `oracle_w9`, `model_w9`), [synth-engine](../specs/synth-engine.md) s4.6, ROADMAP. `render_hash` unchanged (flag off).
