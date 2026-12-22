### D374. Native Vox `chain` agrees with the LLE lane on two programs at a settled swell; the census runs 12,000 ticks
- **Status:** accepted (renumber on merge; on 2026-12-21 D348 to D373 are taken or proposed in open PRs, D360 is the highest on `main`).
- **Decided by:** Claude, per D22; no default change.
- **Context:** the Vox level word and the LLE gap to the Vox clip ([lle-amp-stage](../research/lle-amp-stage.md) addenda 11 to 14) were open; the census of [organ-level-per-engine](../research/organ-level-per-engine.md) ran 9,000 ticks.
- **Decision:** `tools/organ_level_census.py` defaults to 12,000 ticks, deletes old WAVs before a run, and gains `--plain-lle`, `--entry`, `--ticks`. [organ-level-firmware-oracle](../research/organ-level-firmware-oracle.md): at 12,000 ticks, note 60, velocity 100, native `chain` minus the LLE lane to DAC (swell removed) is -0.02 dB (Vintage Vox J3) and +0.04 dB (Vox DC5, derived host).
- **Why:** the boot swell word ramps (Vox J3 lane -38.68 / -34.97 / -33.48 dBFS at 6,000 / 9,000 / 12,000 ticks), so shorter runs bias native minus LLE by 1.1 to 1.8 dB on the five rows measured. The clip residual is not located by this run.
- **Alternatives:** keep 9,000 ticks (rejected: biased); add a Vox level word (rejected: the run shows none needed on two programs).
- **Impact:** one tool, tests, a research note and data file; `render_hash` unchanged. Pipe weight scale, Farfisa state and the percussion consumer stay open.
