### D1158. The B3 key taper joins the default with an OS update file

- **Status:** accepted on merge.
- **Decided by:** owner ("flip everything validated against the LLE as the core default", 2026-12-22), with the D22 guard numbers below shown before the merge (D136).
- **Context:** Four firmware opt-ins landed after the first batch was measured: D1122, D1145, D1147, D1149.
- **Decision:** `--b3-key-weights` (D1147) is on wherever `NS4_WAVE_TABLES` names a readable OS update file (`ns4` and the standalone app fill it from the saved path). Opt-out `--b3-key-weights off` or `--legacy-all`. The plugin and `FirmwareOptions::default()` keep it off. `--sample-pitch fw` and `--synth-fm-unison` stay opt-in; the clean drive became default separately (D1208). The standalone installs the taper and the wheel law while it builds an engine, not on the audio thread.
- **Why:** Lower score is better.

| Switch | 17 clips, mean (base 3.5135) | hardware segments, mean | 384 programs: changed / max dRMS / new clip |
|---|---|---|---|
| key taper | identical | 6 B3 programs 3.757 to 3.728; 4 organ clips 5.277 to 5.135 | 20 / 1.03 dB / 0 |
| clean drive | 3.5106, RMS up to 5.6 dB further from the hardware | (in the 17 clips) | 40 / 18.42 dB / 0 |
| sample pitch | identical | 9 programs 4.052 to 4.103 | 110 / 0.23 dB / 0 |
| FM Unison | identical | 1 program 8.70 to 8.39 | 15 / 3.19 dB / 0 |

  The key taper row was measured again on 2026-12-22 at main `bac8160fd`; the other rows are the first measurement. The key taper passes with little margin on the six B3 programs, and `The Gospel II` gets worse:

| Segment | score, off to on | presence, dB, off to on |
|---|---|---|
| A14 B3 Chords n Solo | 3.86 to 3.82 | -13.43 to -13.29 |
| A24 B3 Jazz Split | 2.39 to 2.37 | -7.01 to -6.78 |
| A34 B3 Praise Split | 2.07 to 2.23 | +0.53 to +1.30 |
| A54 B3 Shade | 6.76 to 6.69 | -6.70 to -6.61 |
| A74 B3 Old Forest | 3.25 to 2.75 | -0.33 to +0.17 |
| A77 The Gospel II | 4.21 to 4.51 | -7.47 to -9.63 |
| organ_b3 | 7.61 to 7.63 | -19.45 to -19.27 |
| fx_reverb | 4.35 to 3.85 | -1.73 to -1.17 |

  FM Unison stays opt-in because it plays copies of the placeholder FM voice. Method: PR 1158.
- **Alternatives:** Keep the taper opt-in because the gain is thin (the owner can still choose this at review); flip FM Unison on its one segment (rejected: not a validated voice).
- **Impact:** `render_opts.rs`, `render_opts_organ_click.rs` (`preload_default_organ_tables`), `nord-gui` `audio/standalone.rs` (`standalone_options`: there `--legacy-all` also switches the installed tables off), `organ/b3_key_taper.rs`, organ-engine 3.4.2. With an OS update file, B3 programs change.
