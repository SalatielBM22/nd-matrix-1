# B3 Leslie: the ARM sets the send gains in one routing batch when the program has the rotary on

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `lle_golden --scenario pno-key --ticks 9000` with `NS4_LLE_FX_INSTALL=1000,25`, `--wav`, `NS4_LLE_DM_DUMP`, the per-chip posts files (`*_pno1_posts.txt`), EEPROM images made by `tools/make_program_eeprom.py` (`B3 Old Forest` from `eeprom-organ.bin`; `B3 Chords n Solo`, rotary on, slow, drive 2.44, from the same base), `NS4_LLE_DM_POKE` as a control only. Builds on `b3-leslie-lane-mixer.md` (PR 854 branch `feat/leslie-chain-route`; reference by path). Numbers and addresses only.
- **Question:** which ARM message writes the lane mixer send gains (`DM 0xB2FFA/0xB2FFC`, record `E-21/E-19`), and what does the Leslie do to presence and brilliance once the ARM sets them (no poke).

## Findings

| # | Finding | Status |
|---|---|---|
| 1 | `B3 Old Forest` has the rotary **off** (`docs/research/leslie-paths.md` s1 row 3), so its routing leaves the sends at 0.0; that is why the earlier runs had `0xC013A` silent | VERIFIED (posts file, dump) |
| 2 | With `B3 Chords n Solo` (rotary on) the ARM sends **one routing batch of 276 words in pass 211**; against the Old Forest batch exactly **10 words differ** ([data](data/b3-leslie-routing-batch.csv)): dry record gain `0xB2FF6/7` 1.0 to 0.0, **Leslie send `0xB2FFA/B` 0.0 to 1.0**, mix words `0x95B3F`, `0x95C07` (0.99999994 to 0), `0xB44ED`, `0xB456D`, `0xC2C45`, `0xC2C91` (1.0 to 0). No poke is involved | VERIFIED (run, diff of the two posts files) |
| 3 | The setter is the program recall routing (rotary flag of the program), not a Leslie speed or drive edit: those write the rotor words (`0xB2F25/26`, `0xB2FA1`, [leslie-paths](leslie-paths.md) s1 row 5) and none of `0xB2FFx`. The exact ARM function of the batch is not named here (OPEN) | VERIFIED (words), OPEN (function) |
| 4 | With the sends set, `0xC013A` carries +7.8e-5 and `0xC010A` -4.7e-5 at the end of the run (Old Forest: 0 and -6e-4 dry) | VERIFIED (dump) |
| 5 | The Leslie element alone changes the PNO core 1 output: the control run with the element routine replaced by the null stub `0x12637B` (`NS4_LLE_DM_POKE=pno1:C2F4A:12637b:1300`) is the same as the run without the pump (RMS -35.57 vs -35.6 dB, bands equal) | VERIFIED (run, control) |
| 6 | Held window (mono mix of the chip's `pno1` buffer, RMS over 0.0875..0.2375 s after the first sound, frame 2,034, 9,000 ticks), band share of the total, **chain not acting** (no pump, or Leslie nulled): `low -0.2, mid -14.4, presence -51.7, brilliance -68.1 dB`, RMS -35.6 dB. **Chain acting** (pump + ARM sends): `low -3.4, mid -20.5, presence -2.8, brilliance -20.1 dB`, RMS -42.1 dB. The Leslie output reaches the transmitted lane (the earlier `0xC00EA` copy test did not) | EMPIRICAL (run; one note, LLE chip buffer; no hardware reference) |
| 7 | The host buffer (FX core 1 output) is **silent** in the rotary-on run (`fx1 last-pass 106`): the FX core stops early in this program, so presence/brilliance are read on the `pno1` buffer, not at the host | VERIFIED (run) |

## Implications

- The three inputs are now all firmware-supplied: pool slot (pump, host-fabricated here), `0xC013A` (mixer, send set by the recall routing batch), output (reaches the `pno1` lane). The Old Forest runs showed a gap because that program has the rotary off.
- The chain makes presence and brilliance appear (+49 and +48 dB in share from an empty floor) while the level drops 6.5 dB; no hardware reference clip of a rotary-on B3 is scored here, so the size is not judged. The 10-word batch is the only input a native route needs (rotary on).
- No engine route or default is changed.

## Follow-ups

- Name the ARM function that builds the pass-211 batch (hook `0xC021D928` neighbours; compare the two EEPROMs' recall) and the rotary flag it reads.
- Score `--leslie firmware` with the same batch against the hardware clip (`emu_vs_hw.py --merge-gap 0.3`), and fix why FX core 1 stops at pass 106 with this program.
