### D290. The Vox organ-side level is the real firmware lane; the `K` gap is downstream; no default flips

- **Status:** accepted 2026-12-05 (no default changes; `ModelDefault` on `Vox` stays `Legacy`)
- **Decided by:** task brief of the repo owner (roadmap bean `ns4-58cz`, follow-up to D285): find what the firmware does for the Vox level, not a fit
- **Context:** after D285 the Vox path read RMS +4.9 dB over the clip with `K = 2.8`, and `K` was an EMPIRICAL fit of three clips (OQ24).
- **Decision:** (1) The Vox level model is bank x swell word x 1.6 x 1.3, VERIFIED against the real firmware lane of PNO core 1 (LLE run, note 60, velocity 100, held window 0.0875 to 0.2375 s: native within 0.05 dB of the lane -33.45 dBFS; the whole-file RMS of the same lane is -36.60 dBFS), locked by a unit test. (2) No organ output stage is added or changed: the gap to the clip lies after the lane (FX chain of the program, host / DAC scale, pedal, recording). (3) `K` stays EMPIRICAL and shared; the evidence for a flip is the table in [organ-vox-level](../research/organ-vox-level.md) s3: `Chain` -6.0 / -6.8 dB, `K = 2.8` +4.9 / +3.9 dB, a Vox `K = 1.7` would read +0.6 / -0.4 dB.
- **Why:** the per-engine `K` spread (Vox 1.6 to 1.8, B3 3.9, Pipe 2.4) is what a downstream or per-program term looks like; fitting `K = 1.7` for Vox would hide it on one clip.
- **Alternatives:** (a) a Vox-specific `K = 1.7` now: smallest error, EMPIRICAL, needs the owner's OK (D22). (b) `Chain` for Vox: no fit, 6 to 7 dB quiet. (c) Wait for the LLE FX chain to run the program's amp / reverb and measure lane to host.
- **Impact:** `crates/nord-core/src/organ/vox_layer.rs` (test only), [organ-vox-level](../research/organ-vox-level.md), OQ24, ROADMAP 7b.3.
