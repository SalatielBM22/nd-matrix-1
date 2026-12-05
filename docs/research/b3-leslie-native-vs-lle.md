# B3 Leslie: the native firmware Leslie against the real chain (LLE) on the same note

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `ns4 render-patch` (this branch, release) of `B3 Chords n Solo` (rotary on), note 60, velocity 100, 24,000 frames, hold 12,000, `--firmware-all --firmware-routing` with and without `--leslie firmware [--leslie-ring frozen|advance|firmware]`; `lle_golden --scenario pno-key --ticks 9000 --wav` on the EEPROM of the same program with the pump (`NS4_LLE_FX_INSTALL=1000,25`) and without it, [b3-leslie-send-gains](b3-leslie-send-gains.md) (PR 855 branch, by path); `docs/research/data/emu_vs_hw_b3_merged_leslie.json` for the hardware clip scores. Numbers only.
- **Question:** does the native opt-in (`fx::FwLeslieE40`, `--leslie firmware`, D22 / D63 / D98) already match the real Leslie chain run by the firmware, and if not, which verified constant differs.

## Findings

Held window as in `compare_core_lle.py` (mono mix, RMS over 0.0875..0.2375 s after the first sound; the native onset is the first sample at 1 % of the file peak, the LLE onset is the first non zero frame). Band shares are `10 log10(band energy / energy 20 Hz..21 kHz)`.

| Run | RMS dB | sub | low 100-400 | mid 400-2k | presence 2-8k | brilliance 8-16k |
|---|---|---|---|---|---|---|
| native, engine rotary (`--leslie` off) | -21.1 | -42.4 | -2.4 | -3.8 | -45.3 | -75.4 |
| native `--leslie firmware`, ring `advance` (the opt-in default) | -29.1 | -43.6 | -1.6 | -5.1 | -37.7 | -89.2 |
| native `--leslie firmware --leslie-ring frozen` | -71.4 | -43.9 | -1.4 | -5.5 | -48.7 | -81.0 |
| native `--leslie firmware --leslie-ring firmware` (`PASS_RESET8`) | -36.6 | -49.2 | -6.0 | -8.1 | **-2.4** | **-17.2** |
| LLE, chain not acting (no pump) | -35.6 | -24.5 | -0.2 | -14.4 | -51.7 | -68.1 |
| LLE, chain acting (pump + ARM sends) | -42.1 | -32.6 | -3.4 | -20.5 | **-2.8** | **-20.1** |

| # | Finding | Status |
|---|---|---|
| 1 | The native opt-in with the default ring `advance` does **not** reproduce the real chain: presence -37.7 against -2.8 dB and brilliance -89.2 against -20.1 dB (shares) | VERIFIED (run, same note) |
| 2 | The native opt-in with the ring `firmware` (`RingAdvance::PASS_RESET8`, the pointer re-base every 8th pass that the firmware's pass routine does in the booted state) **matches the real chain** in the two bands that the Leslie adds: presence -2.4 against -2.8 dB, brilliance -17.2 against -20.1 dB (within 0.4 and 2.9 dB); low -6.0 against -3.4, sub and mid differ by the program's other chain stages that only the LLE runs | VERIFIED (run) |
| 3 | So the bright presence/brilliance of the real chain is the **ring pointer sawtooth** (`fw_leslie_ring.rs` doc: "about 25 dB too bright against the hardware clip"), not a gain, rotor speed or table constant: the three loop gains (`0.005/0.5/0.5/0.5`) and the speed words are the same in both runs (LLE: `E-28..E-25` read back from the dump, speed words `0x22B00`, `0x26000`, `0x15D00` = the native `SLOW_SPEED_WORDS`) | VERIFIED (words), the cause EMPIRICAL (ring variants) |
| 4 | Against the hardware clip the ring `firmware` is the worst variant (merged stream, 96 notes: score **8.91**, presence +8.9, brilliance +23.3 dB; `advance` 5.6, `frozen` 5.1, engine default 4.52, `data/emu_vs_hw_b3_merged_leslie.json`) | VERIFIED (committed results) |
| 5 | Level: chain acting against not acting is -6.5 dB in the LLE, -15.5 dB native `firmware` ring, -8.0 dB native `advance`; the native chip has a level stage that the chip buffer lacks, so only the shape is compared | EMPIRICAL |

## Answer

- The native opt-in **is** the real chain when its ring is `firmware`: the LLE, which runs the unmodified PNO routine with the ARM's words, reproduces the sawtooth. That agreement is why the clip says the real chip is **less** bright than the firmware code run alone: something in the hardware that neither the oracle nor the LLE has (the ring DMA history that `fx-leslie.md` s10 and OQ42 name) keeps the history pointers from the 8-pass re-base. This is a difference of behaviour, not a verified constant: **no constant is changed** and `advance` stays the best fit of the hardware.
- No default changes, nothing is added to the engine. The B3 clip scores with the Leslie on stay as in finding 4 (default 4.52, `fw-advance` 5.6, `fw-ringfw` 8.91, merged stream).

## Follow-ups

- Find what the hardware does to `DM 0xC00DC` / the pointer words `0xE3594`, `0xE3596`, `0xE319C`, `0xE319E` between passes (the ring DMA): dump them per pass in the LLE (`NS4_LLE_DM_TRACE`) and compare with the 8-pass sawtooth.
- Mid and sub shares differ between the LLE chip buffer and the native render: the LLE has the program's other stages (Amp drive `0xB2F2D/31`), the native engine does not run them in the firmware Leslie path.
