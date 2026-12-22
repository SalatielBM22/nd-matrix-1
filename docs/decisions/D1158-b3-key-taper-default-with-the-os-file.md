### D1158. The B3 key taper joins the default with an OS update file

- **Status:** accepted on merge.
- **Decided by:** owner ("flip everything validated against the LLE as the core default", 2026-12-22), with the D22 guard numbers below shown before the merge (D136).
- **Context:** Four firmware opt-ins landed after the first batch was measured: D1122, D1145, D1147, D1149.
- **Decision:** `--b3-key-weights` (D1147) is on wherever `NS4_WAVE_TABLES` names a readable OS update file (`ns4` and the standalone app fill it from the saved path). Opt-out `--b3-key-weights off` or `--legacy-all`. The plugin and `FirmwareOptions::default()` keep it off. `--fx-clean-drive`, `--sample-pitch fw` and `--synth-fm-unison` stay opt-in.
- **Why:** Lower score is better.

| Switch | 17 clips, mean (base 3.5135) | hardware segments, mean | 384 programs: changed / max dRMS / new clip |
|---|---|---|---|
| key taper | identical | 6 B3 programs 3.742 to 3.730; 4 organ clips 5.305 to 5.135 | 20 / 1.03 dB / 0 |
| clean drive | 3.5106, RMS up to 5.6 dB further from the hardware | (in the 17 clips) | 40 / 18.42 dB / 0 |
| sample pitch | identical | 9 programs 4.052 to 4.103 | 110 / 0.23 dB / 0 |
| FM Unison | identical | 1 program 8.70 to 8.39 | 15 / 3.19 dB / 0 |

  The key taper passes with little margin: 4 of the 6 B3 programs score slightly worse and `The Gospel II` loses 2.15 dB of presence. FM Unison stays opt-in because it plays copies of the placeholder FM voice. Method and per-segment values: PR 1158.
- **Alternatives:** Keep the taper opt-in because the gain is thin (the owner can still choose this at review); flip FM Unison on its one segment (rejected: not a validated voice).
- **Impact:** `render_opts.rs`, `render_opts_organ_click.rs`, `organ/b3_key_taper.rs`, organ-engine 3.4.2. With an OS update file, B3 programs change.
