### D28. The firmware amp stays the default; the Vox presence residual is not assigned to the amp

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/fx-amp-twin-port`; evidence [fx-type-map](../research/fx-type-map.md) s12)
- **Context:** [organ-presence-gap](../research/organ-presence-gap.md) left the Vox presence / brilliance 7.5 / 9.7 dB under the clip and pointed at a missing amp / cabinet port.
- **Decision:** No amp or default change. The drive stage and cabinet (D22) already cover Twin, Twin II, JC, JC II, Small, Small II with oracle words; the residual is attributed to the organ bank and Mod 2, not the amp.
- **Why:** With the amp on, presence / brilliance are -7.5 / -9.7 dB; amp input level up to +24 dB, every other amp type and all `FirmwareFx` ports leave 5.5 / 6.4 dB at best; B3 is bit identical for both amp paths (amp off in its program).
- **Alternatives:** Fit a presence shelf after the cabinet (rejected: the cabinet words are oracle exact, and the fit would hide the organ bank gap); flip `vox` on the clip score (rejected: D22 and D25 bars).
- **Impact:** None on renders or `render_hash`; the same with the flag on.
