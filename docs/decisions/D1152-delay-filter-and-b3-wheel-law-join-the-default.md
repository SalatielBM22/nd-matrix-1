### D1152. Delay feedback filter and B3 wheel law join the default

- **Status:** accepted on merge.
- **Decided by:** owner ("flip everything validated against the LLE as the core default", 2026-12-22), with the D22 guard numbers below shown before the merge (D136).
- **Context:** Six opt-ins hold values verified against the firmware (D365, D465, D289, D485, D486, D500; [optin-batch-measurement](../research/optin-batch-measurement.md)).
- **Decision:** Flip the two that do not regress.
  - `FirmwareFx::delay_fb_filter` is on in `ALL` / `PARITY`. Opt-out `--legacy-delay-fb-filter` (also off with `--legacy-fx-ports`, `--legacy-all`).
  - The B3 wheel law is on wherever `NS4_WAVE_TABLES` names a readable OS update file (`ns4` and the standalone app fill it from the saved path). Opt-out `--b3-wheel-law off` or `--legacy-all`. The plugin and `FirmwareOptions::default()` keep it off.
  - `--fx-delay-ping-pong`, `--chorus-ext40`, `--b3-percussion-gain` and `--b3-percussion-envelope` stay opt-in.
- **Why:** Numbers below. Lower score is better.

| Switch | 17 clips, mean (base 3.5135) | 4 organ clips, mean (base 5.305) | 384 programs: changed / max dRMS / new clip |
|---|---|---|---|
| delay feedback filter | 3.5135 (3 clips move by at most 0.07 dB) | identical | 144 / 1.94 dB / 0 |
| B3 wheel law | identical | 5.278 | 20 / 0.05 dB / 0 |
| delay ping-pong | 3.5182 | identical | 80 / 2.84 dB / 1 |
| CHOR 40-bit | identical scores | identical | 49 / 0.00 dB / 0; CPU 19.50 s against 3.36 s per 120 s |
| percussion gain | identical | 5.478 | 6 / 1.61 dB / 0 |
| percussion envelope | identical | 5.510 (`B3 Shade` presence -3.28 dB) | 6 / 1.67 dB / 0 |

  The delay filter is neutral on the clips, not better: it is flipped on the firmware evidence. On the six B3 programs of the Part A video (measured later, PR 1158) the wheel law alone reads slightly worse, 3.742 to 3.757, so read it as neutral too. Per-clip values and method: PR 1152.
- **Alternatives:** Flip all six (rejected: ping-pong and both percussion switches score worse, CHOR 40-bit costs about 6x CPU for a difference below -80 dB); leave the wheel law opt-in because it needs a user file (rejected: the WAVE bank already defaults on the same way); make the plugin load the law by default (not done: the plugin's firmware tables are opt-in there).
- **Impact:** `fx/firmware_fx.rs`, `render_opts_delay.rs`, `render_opts.rs`, `render_opts_organ_click.rs`, `sweep_flags.rs`, `rank_groups.rs`, effects-and-routing and organ-engine specs. The default render changes for programs with a delay and, with an OS update file, for B3 programs. `render_hash` (D22) needs no re-baseline: the whole stream stays `ca943a2ec1e693a218bd419969f1e27c9b99d06e7abf0de5316bc8c771922723` and all five segments pass `NS4_GOLDEN_EXACT=1` on Windows x86_64 release. It does not see either flip: each FX sweep step runs 4,000 frames (83 ms), shorter than its shortest delay (127 ms), and the golden engines load no update file.
