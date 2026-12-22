### D360. B3 presence gaps both modelled: the ring DMA is FIR0 and the processor is bit exact; the clip re-measure is pending a local run
- **Status:** accepted (renumber on merge). **Decided by:** Claude, per D22; no default changes.
- **Context:** ROADMAP (2026-11-15) and audio-remaining row 9 listed the Leslie ring DMA and the B3 processor `0x121E2B` as the two gaps behind the B3 presence residual (mid +3, brilliance +5 dB). D286, D288, D304 and D306 later modelled both, but the ROADMAP line and the D126 `RingDma` doc still read as open.
- **Decision:** record both as modelled and verified ([b3-presence-gaps-status](../research/b3-presence-gaps-status.md)); mark `RingDma` superseded by `FirAccel`; leave every default unchanged.
- **Why:** the 76 `b3_bass_fw` unit tests (including the 48 call B3 processor golden) pass on the OS v1.68 update file; the `fir_accel` tests pass; the D126 table-copy reading is falsified by D304. The clip residual needs the local video segment, so it is not re-measured and no number is claimed.
- **Alternatives:** delete `RingDma` now (rejected: the D126 reproduction commands cite `--ring-dma`); claim a dense-input bit-exact result (rejected: only the 48 call chord golden was run).
- **Impact:** docs and a doc comment; the local follow-up commands are in the note s4.
