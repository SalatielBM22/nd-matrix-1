### D21. Organ model to DSP path map

- **Status:** accepted 2026-11-13
- **Decided by:** Yuri Olive (accepted by merging PRs #116, #122, #126; evidence [organ-model-paths](../research/organ-model-paths.md), [b3-tone-source](../research/b3-tone-source.md), [b3-generator](../research/b3-generator.md))
- **Context:** Several notes attributed the PNO core 1 oscillator bank `0x122620` to the B3 tonewheels, then to string resonance, and listed the B3 tone source as unlocated. The firmware slot allocator de-duplicates shared generators, so the settled-state sweep saw only idle re-installs.
- **Decision:** `Edt_Org_kModel` (string pool order `B3, Vox, Farfisa, Pipe1, Pipe2, B3 Bass`) selects these PNO core 1 routines:

| Model | Generator | Processor / mix stage | Status |
|---|---|---|---|
| B3 (0) | `0x121BBE` (slot 1) | `0x121E2B` | VERIFIED (run): nine Hammond drawbar partials, bin ratios 1 : 2.04 : 3.04 ... 16.26 |
| Vox (1) | `0x12272D` | `0x1229B3` | VERIFIED (run): chord at 12-TET ratios; weights come from the ARM sender `0xC0224468` |
| Farfisa (2) | `0x122A71` (shared) | `0x122B85` | EMPIRICAL (not replayed) |
| Pipe1 (3), Pipe2 (4) | `0x122620` (92-wheel bank) | `0x12268F` (mix stage) | VERIFIED; the two differ in one word, `DM(0x9594E)` |
| B3 Bass (5) | `0x121BBE` | `0x122296` | EMPIRICAL (not replayed) |

  All messages go to PNO core 1 only; no organ id reaches ORG, SY, SMP or FX. The Rust engine follows the map: `ToneWheelSource::ModelDefault` uses the firmware bank for Pipe1 / Pipe2; B3 uses `Legacy` by default and `B3Wheels` (generator ladder and wheel tables) as an opt-in; Vox, Farfisa and B3 Bass stay on `Legacy`.
- **Why:** Each row is reproduced by `tools/arm_slot_owners.py` (`boot`, `fresh`, `chips`) and `tools/arm_model_paths.py`, then replayed through `sharc-chain` / `sharc-pass`. The earlier readings "tonewheel bank = B3" and "string resonance" are superseded.
- **Alternatives:** One shared tonewheel model for B3 and Pipe (disproved: Pipe selects the bank, B3 the generator); treating the B3 processor as the oscillator (it is an 80-tap dot product of the generator ring plus three all-pass stages).
- **Impact:** [organ-engine](../specs/organ-engine.md) s3.1.1 and s3.1.6; TD-04; the oscillator-bank role question leaves [OPEN-QUESTIONS](../OPEN-QUESTIONS.md). Open: Farfisa and B3 Bass replays, B3 per-key weights, Vox weights.
