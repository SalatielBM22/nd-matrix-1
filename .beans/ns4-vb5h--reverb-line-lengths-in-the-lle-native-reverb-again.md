---
# ns4-vb5h
title: 'Reverb: line lengths in the LLE, native reverb against the firmware reverb'
status: completed
type: task
priority: normal
created_at: 2026-12-20T13:35:09Z
updated_at: 2026-12-20T23:51:00Z
parent: ns4-tg1t
---

**Context**: fx_parity_null: reverb is the only FX family without a default firmware port (FirmwareFx::PARITY has reverb and reverb_mix off): 24 cases, engine null -20.8 to +17.0 dB, a null worse than silence at amount 127 for every type. The LLE does install the multi-tap reverb routines (lle-program-reverb) but the ARM sets no line lengths [obj+0x34], [obj+0x38] (D323), so the tail is silent and no engine-versus-firmware reverb comparison exists. --firmware-reverb moves 348 of 384 programs, rarely above 3 dB.

**Higher Goal**: The native reverb is compared with the firmware reverb run by the LLE (tail, level, mix, GLOBAL on) and the gap is either closed or recorded.

**Acceptance Criteria**
- [x] Find the writer of the reverb record fields +0x34 and +0x38 (D323 candidates) and deliver it in the harness; the LLE host has a reverb tail in the note (PR #987, D349, `NS4_LLE_BOOT_POOLS=1`).
- [x] native reverb tail level and decay time against the LLE for 3 types (`BoothPredelay`, `Hall`, `Cathedral` in the full LLE; 6 types via `reverb_lle_compare`), numbers in `docs/research/lle-reverb-compare.md`.
- [x] Decision input for `--firmware-reverb` and OQ34 `reverb_mix` recorded (D355, renumber on merge; no default flip).

**Out of Scope**: Hardware reverb clips (OQ34 owner), FX Core 2.

**Summary of Changes**:
- Measured full multi-chip LLE (`lle_golden --dir C:/tmp/lledir5 --scenario pno-key --ticks 20000` with `NS4_LLE_BOOT_POOLS=1`) for control, `BoothPredelay` (`1BA=3`), `Hall` (`1BA=8`), and `Cathedral` (`1BA=10`): `0.65–0.83 s` tail rises `+9.34`, `+12.65`, `+13.89 dB` over control and stereo width opens from `0.042` to `1.230–1.483`.
- Added `crates/nord-tools/src/reverb_lle_metrics.rs` and `crates/nord-tools/src/bin/reverb_lle_compare.rs` comparing `FwReverbMulti` (`sharc-fx` oracle) against the native FDN on impulse, held chord, and noise burst (`mix = 1.0` and `mix = 0.299`), writing listening WAVs to `C:\tmp\reverb-lle-listen` (not committed).
- Added opt-in `LayerFxChain::fw_reverb_predelay: bool` (default `false`, D22/D136) in `crates/nord-core/src/fx/{mod,reverb_variation}.rs` using the verified `0x9438d` Booth/Room variation pre-delay deltas (`97.9 ms` / `137.9 ms`), with failing-first test `fw_reverb_predelay_matches_booth_and_room_firmware_deltas`.
- Updated `docs/research/lle-reverb-compare.md`, `docs/DECISIONS.md` (D355, renumber on merge), `docs/OPEN-QUESTIONS.md` (OQ34), `docs/ROADMAP.md`, `docs/specs/effects-and-routing.md`, and `docs/specs/lle-engine.md`.
