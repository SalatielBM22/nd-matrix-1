### D193. Amp LP24 / HP24: default flip proposed, not made; type 9 words VERIFIED; multi-call golden

- **Status:** proposed 2026-11-21
- **Decided by:** the amp-lp24 follow-up session; the owner decides the flip.
- **Context:** D188 ported the routine opt-in with type 9 words assumed equal to type 8 and a single-call golden. The coordinating session asked for the missing validation and a ranking.
- **Decision:** (1) type 9 words captured separately: equal to type 8 at all 249 indices, tag upgraded to VERIFIED; (2) a 24-call golden from the booted template with the table words, under 1e-5 against the oracle; (3) `program_rank --amp-filters --flip fx_amp_lp24`: the 26 programs with an LP24 / HP24 amp go from mean 5.29 to 1.59 against the all-firmware render (13 improve, 13 unchanged, 0 worse). **Propose** `lp24` into `PARITY`; do not make it.
- **Why:** the ranking proves wiring only. The oracle proves the routine, not the sound on hardware; no LP24 / HP24 hardware clip exists, and the Mid mapping, Mid Freq index and rate scale are ASSUMED (D22).
- **Alternatives:** flip now (rejected: no hardware evidence); leave out of the reference (rejected: the ranking could not show the port).
- **Impact:** `tools/fx_lp24_capture.py`, `tools/program_rank_amp.py`, `crates/nord-tools` (`--amp-filters`, `fx_amp_lp24` flip group, `lp24` in the ranking reference), `fx/tests_fw_lp24_calls*.rs`, data CSVs, `docs/research/amp-types-789.md` s6, s7.
