### D307. The +14 dBFS `PNO2` window peaks are the pre-filter stage record of the SUPER 2..4 / WAVETABLE stages (DC and onset spike), not an over-unity output or a forward bug (proposed)

- **Status:** proposed 2026-12-16 (research only; renumber on merge if another branch takes D307).
- **Decided by:** the task of the parent session (bean `ns4-8lfz`, [wavetable-window-scale](../research/wavetable-window-scale.md)); owner to confirm.
- **Context:** the chain census listed 5 programs at +14.2 to +14.9 dBFS on the `PNO2` window `0xC1F89:8:1`.
- **Decision:** (1) The set is the 10 programs that upload a per-program wavetable (+8.1 to +14.9); all other synth programs are at most +6.0. (2) Live ARM + SHARC runs: Dance Lead (SUPER 2..4) has window mean +1.63 (DC) with AC rms 0.38; Gravity Whl (WAVETABLE) has rms 0.43 and a first-frame spike 2.78; Smooth Lead reads peak 0.449, rms 0.126. (3) `Router.forward_l2` pokes the word unscaled; the window is before filter, layer gain and FX, so it is not a level. No code, default or option changes.
- **Why:** the three numbers explain the peak without a skipped scale; native whole-render peaks of the 5 are -14.4 to -27.7 dBFS and none clips.
- **Alternatives:** scale the forward (rejected: no evidence of a missing scale, the poke is verbatim); add a DC-removed tap (deferred, follow-up in the research note).
- **Impact:** docs only: [wavetable-window-scale](../research/wavetable-window-scale.md), bean `ns4-8lfz`.
