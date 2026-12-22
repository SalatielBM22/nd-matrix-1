### D301. The SY output frame carries one stereo pair per synth layer (words 0, 2, 4); the chain tap reads layer A only by default and `--sy-slots` opts into the sum

- **Status:** accepted 2026-12-07 (number 301 chosen above D300 of PR 877; renumber if another branch takes it)
- **Decided by:** Claude (agent), on the parent session's task (bean `ns4-ciwx`)
- **Context:** the chain census ([chain-tap-census](../research/chain-tap-census.md) cause 2) found 7 SAMPLE programs whose voice starts but whose SY ring stays 0.
- **Decision:** (1) The sample voice output word `DM(0x92433)` (`rec+0x33`, the frame offset the SY adds the voice to) is 2 per synth layer: 0 for A, 2 for B, 4 for C; the default tap (words 0 and 1) hears layer A only. (2) `sharc-live --sy-slots N` (chip spec token `slots` in `tools/arm_dsp_route.py`) sums N stereo pairs; default 1 keeps the old tap, so the census and every default are unchanged. (3) `tools/sy_slot_census.py` lists the affected programs.
- **Why:** [sample-sy-slots](../research/sample-sy-slots.md): 6 of the 7 programs reach the ring with the `slots` tap (1,623 to 1,627 audio ticks each) and the control Acoustic Guitar is bit identical; all six have no sample on layer A.
- **Alternatives:** change the default tap to the sum (rejected: moves the committed census, the sum is not level calibrated); route the layer pairs into the LLE chains now (open: the consumer of words 2 to 5 is not identified, bean `ns4-n14d`).
- **Impact:** new opt-in flag and tool only; no default, golden or pin changes. Unclocked Pad is a different case (layer B arpeggiator at 16 bpm, no voice within 16,200 ticks).
