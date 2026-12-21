# Organ level against the LLE lane on a grid: Vox holds to 0.11 dB, Farfisa does not, Pipe parity stays open, percussion enable does not reach the lane

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 container (`.exe` offset `0x79CB30`, fnv1a64 `5fd75f195e3671be` reproduced), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `lle_golden --scenario pno-key --notes N --velocity V` (`--velocity` is on `main`), `ns4 render-patch`, `tools/organ_level_census.py` (new `--note`, `--velocity`, `--farfisa-processor`), `tools/organ_level_collect.py`, `NS4_LLE_DM_RWATCH`, `sharc-disasm`. Builds on [organ-level-firmware-oracle](organ-level-firmware-oracle.md) (D374), [organ-farfisa-bass](organ-farfisa-bass.md), [organ-percussion-oracle](organ-percussion-oracle.md).
- **Question:** (1) which stage explains the native Farfisa gap to the LLE lane, on more than two programs; (2) is the Pipe +14.4 dB a measurement, and which Pipe programs can be compared; (3) who reads `DM 0xB44B6..0xB44C0` and what does it do to the lane; (4) does "native Vox = LLE lane within 0.05 dB" hold beyond two programs?

Convention of D374: mono mix, RMS over 0.0875 to 0.2375 s after the first sound, 12,000 ticks (settled swell), LLE host in DAC terms, delta = native `chain` with the organ FX off, minus LLE host DAC, minus `SWELL_BOOT_DB` (4.1537). Tags follow `.agents/rules/provenance-in-code.md`. Raw rows: `data/organ-level-farfisa-grid.json`, `organ-level-pipe-grid.json`, `organ-level-vox-grid.json`, `organ-percussion-reader.json`.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Vox, 7 factory programs x notes 48, 60, 72 x velocity 64, 100 (42 rows, plain LLE run, host derived as lane - 8.56 dB): native minus LLE is -0.05 to +0.11 dB, mean +0.02, 34 of 42 rows within 0.05 dB, 40 within 0.10.** The largest are Vintage Vox J3 at notes 48 and 72 (+0.11, +0.07). At note 60 all 7 programs sit at +0.01 to +0.06 dB (note 48: -0.01 to +0.11; note 72: -0.05 to +0.07), so the "within 0.05 dB" of D374 holds for 5 of 7 programs at note 60 (Vox Im Down +0.059 and Vox Like Me +0.052 exceed it) and not on the whole grid: the claim is 0.11 dB. The host is derived from the lane, so this tests lane to native only; the `-8.56` DAC step itself was measured on one program (J3). | VERIFIED (lane to native, 42 rows); EMPIRICAL (DAC step, n = 1) |
| 2 | **In this scenario velocity 64 against 100 changes neither Vox operand nor the sounding Farfisa lane.** Lane and native `chain` differ by 0.00 dB on all 21 Vox pairs; the LLE Farfisa lane by 0.00 dB on the 14 sounding pairs. The 3 Fan Club Piano pairs have no lane (silent) and their native `chain` does change with velocity (note 60: -27.08 to -27.42 dB); Pipe has no paired velocity runs. Only velocities 64 and 100 were run (the native `--farfisa-processor` column at 100 only); no claim about other velocities. | VERIFIED (runs) |
| 3 | **Farfisa: 10 sounding programs (2 factory + 8 drawbar variants), 44 rows over 30 distinct program and note settings (14 have both velocities, 16 only velocity 100; the mean and median below are over the 44 rows, which count the 14 repeated settings twice): native minus LLE is +0.3 to +33 dB, mean +12.9, median +10.1; it is not one gain.** The two factory programs at all notes: +8.7 to +15.1 (n = 12, mean +10.6). The third factory Farfisa (Fan Club Piano) is silent on the LLE lane. | EMPIRICAL |
| 4 | **The ARM words that differ between drawbar variants are not the key weight.** The key weight `1/48` (`0x3CAAAA80`) is posted at `DM 0x96020, 0x96082, 0x960F0, 0x96155` for note 60 in every variant (identical). What co-varies with the register between drawbar variants are 16 words in `DM 0xC2C2C..0xC2C3C` (state words, role not decoded), `0xC2CC8..0xC2CD3` (six tab words, 0.75 per enabled tab, 0 otherwise), `0xC2D5A..0xC2D5E` (tab gains 0.25 / 0.5) and `0xC2D76..0xC2D79` (sum weights 0.60 / 0.18 / 0.13 / 0.09 full, 0.31 / 0.31 / 0.22 / 0.16 single tab). The lane moves from -21.4 (all stops) to -25.7 and -34.7 dBFS with one tab. | EMPIRICAL (word diff of 4 runs of `pno1_posts.txt`, local files not committed; co-variation, not shown to be the cause) |
| 5 | **Neither native Farfisa path reproduces it.** The default bus (wheels, drawbar sum, formants) is +8.7 to +10.0 dB over the lane at full stops; the opt-in firmware key stage (`--farfisa-processor on`: key weight 1/48 and the measured line gain) is **-7.6 to -16.1 dB** under it on the factory programs (n = 6, mean -13.7) and -17.9 to +17.9 on the variants. The first reads the register as a level-neutral mix; the second applies the key weight but not the tab words of finding 4. The gap co-varies with the register words of finding 4; the cause is untested (no native stage with those words was tried). The key weight is constant across variants, so it does not explain the spread. No core change. | EMPIRICAL (stage located by the word diff; no model) |
| 6 | **Pipe +14.4 dB is arithmetic, not a measurement:** `20 log10(0.08 / (127 * 1008 * 2^-23))` = 14.390 dB, the Legacy bus constant over the ARM weight unit (`output_level::LEGACY_BUS_OVER_UNIT`). On the grid, 4 of 13 Pipe programs sound on the LLE lane; the native render holds other layers, so the deltas (+6.7, +16.7, +18.4, +20.3 dB) are not organ-only and do not test the constant. | VERIFIED (arithmetic); OPEN (organ-only level) |
| 7 | **Percussion block reader:** the 11 words `DM 0xB44B6..0xB44C0` are read by six instructions of PNO core 1 at pc `0x12216B` (`B44B6`), `0x12216E` (`B44BA`), `0x122171` (`B44B8`), `0x122174` (`B44BC`), `0x122189` (`B44BE`) and `0x12221E` (`B44C0`), 18,182 reads each (9,090 for `B44C0`) over 12,000 ticks, **identical with percussion on and off**. The code at `0x2442D6..0x244318` (byte offset 2 x pc) forms `F3 = B44B6 * F2 + B44BA`, `F4 = B44BC * F2 + ...`, a clip by `F3`, a square times `B44BE`: an envelope-shaped branch inside the B3 processor region. | VERIFIED (RWATCH, listing read EMPIRICAL) |
| 8 | **In the live LLE the enable never reaches the block.** Old Forest (percussion on, soft, slow, 2nd) against the same program with `--percussion off`: the block receives only its boot values (`B44C0 = 1.0`, `B44B8 = 0.99994 / 0.99999`, `B44BA = 8.6e-4`, `B44BC = -2.4e-5 / -5.5e-5`), no later write, in both runs; the `pno1` lane differs by **-0.0012 dB RMS** (residual -43.7 dB re the off lane; one spectral line, 523 Hz, 2.0 dB lower with percussion on). The oracle's 0.7 dry gain ([organ-percussion-oracle](organ-percussion-oracle.md)) needs an ARM write of `B44C0 = 0.7` that the program recall does not make here. | EMPIRICAL (n = 1 program) |

## 2. Reproduce (paths relative to the repository root; `.reference/` and `target/` are git-ignored)

Setup is the one of [organ-level-firmware-oracle](organ-level-firmware-oracle.md) s2 with one correction: **`lle_golden` reads `boot_log.jsonl` from `DIR/`, not `DIR/arm/`** (`golden/fw.rs`, `BOOT_LOG_FILE`; with the file in `arm/` the Vox J3 lane read -29.33 instead of -33.48 dBFS). Run `cp target/bulk/boot_log.jsonl $D/` (and keep a copy in `$D/arm/`).

```bash
export CARGO_TARGET_DIR=target/ci1100
cargo +1.100.0 build --release -p nord-core --bin ns4 && cargo +1.100.0 build --release -p nord-tools --bin lle_golden
CEN="uv run python tools/organ_level_census.py --ns4 $CARGO_TARGET_DIR/release/ns4 --lle $CARGO_TARGET_DIR/release/lle_golden \
  --lle-dir $D --base-eeprom $D/arm/eeprom.bin --programs-root .reference/programs --work .reference/work --ticks 12000"
# Vox (plain run, host = lane - 8.56 dB), one line per program, note and velocity:
$CEN --plain-lle --entry "Program/Bank A/Vintage Vox J3.ns4p" --note 48 --velocity 64
# Farfisa (install run); drawbar variants are made with ns4 store-program (the base program is left alone; the variant files are not committed). The eight variants are `ns4 store-program BASE OUT --drawbars D` for BASE in `Bank C/Farfisa II` and `Bank A/Tiny Transistor` and D in `8,8,8,8,8,8,8,8,8`, `8,0,0,0,0,0,0,0,0`, `0,0,0,8,0,0,0,0,0`, `0,0,0,0,0,0,0,0,8`:
mkdir -p .reference/programs_var/Variants
$CARGO_TARGET_DIR/release/ns4 store-program ".reference/programs/Program/Bank C/Farfisa II.ns4p" .reference/programs_var/Variants/FarfisaII_db800000000.ns4p --drawbars 8,0,0,0,0,0,0,0,0
# the native firmware key stage needs the OS update file: export NS4_WAVE_TABLES="<path of the extracted v1.66 update>" (or save it in the app settings) first,
# else the render falls back to the default bus and the census leaves proc_nofx empty
$CEN --entry "Program/Bank C/Farfisa II.ns4p" --note 60 --velocity 100 --farfisa-processor
# merge rows into the data files
uv run python tools/organ_level_collect.py docs/research/data/organ-level-vox-grid.json rows_1.jsonl rows_2.jsonl
# percussion reader: install run, read watch on the block (hex addr, decimal len and limit)
NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 \
  NS4_LLE_DM_RWATCH=pno1:B44B6:11:100000 NS4_LLE_DM_RWATCH_FILE=rw.txt \
  lle_golden --dir $D --scenario pno-key --ticks 12000 --wav out     # eeprom-organ.bin from tools/make_program_eeprom.py
sharc-disasm $D/PNO/core1_sram.bin 0x2442B0 0x244470                  # byte offset = 2 x pc
```

Factory census facts used: 384 programs; organ engines B3 361, Pipe1 7, Pipe2 6, Farfisa 3, Vox 7 (`ns4 inspect --json`, model of layer A). The LLE `--notes N` and the new `--velocity V` set the note script; the key is down at `ticks / 8`.

## 3. Results

Farfisa (full table in the JSON; delta = native default bus minus LLE, swell removed, dB):

| Program (drawbars) | note 48 | 60 | 72 | opt-in key stage minus LLE (48 / 60 / 72) |
|---|---|---|---|---|
| Farfisa II (factory) | +9.9 | +8.7 | +9.9 | -12.6 / -15.9 / -16.1 |
| Tiny Transistor (factory) | +15.1 | +10.1 | +9.6 | -7.6 / -14.7 / -15.5 |
| Farfisa II, 888888888 | +9.5 | +10.0 | +9.5 | -14.6 / -16.4 / -17.9 |
| Farfisa II, 800000000 | +0.3 | +0.7 | +7.4 | -9.3 / -12.3 / -7.6 |
| Farfisa II, 000800000 | +20.0 | +14.9 | +9.8 | +9.3 / +2.5 / -3.6 |
| Farfisa II, 000000008 | +4.4 | +8.8 | +6.0 | -4.7 / -2.7 / -6.2 |
| Tiny Transistor, 888888888 | +17.7 | +13.2 | +13.5 | -8.1 / -14.5 / -14.3 |
| Tiny Transistor, 800000000 | +33.0 | +30.8 | +23.7 | +17.9 / +13.6 / +5.5 |
| Tiny Transistor, 000800000 | +24.5 | +18.6 | +14.4 | +9.2 / +1.2 / -3.6 |
| Tiny Transistor, 000000008 | +12.8 | +11.4 | +16.6 | -2.7 / -6.0 / -0.4 |

(Velocity 100; at note 60 velocity 64 repeats every value.) The variants test the register path; they are derived programs, not factory ones, and the factory bank has only three Farfisa programs of which two sound on the lane. Native Farfisa `--organ-level` is ignored on the default bus (D113 note), so `chain` here is the default Farfisa bus with the FX path 0.3732.

## Implications

- Quote native Vox level as "within 0.11 dB of the LLE lane at 12,000 ticks on 7 programs, notes 48 to 72, velocities 64 and 100", not "exact to 0.05 dB".
- A Farfisa level port should try the candidate words (the three ranges of finding 4 and the undecoded `0xC2C2C..0xC2C3C` block), not another bus constant: a gain on the default bus would fit the full-stop programs (+9 to +10) and miss single-tab ones by up to 30 dB. The opt-in key stage is a different 25 dB off in the other direction.
- Do not use `LEGACY_BUS_OVER_UNIT` as a measured Pipe offset. An organ-only native Pipe render (other layers off) is the missing operand.
- Do not extend the `--b3-percussion-gain` 0.7 dry gain on LLE grounds: the LLE lane shows no 0.7 when a program with percussion on is recalled.

## Follow-ups

**Update (D396, [organ-farfisa-register-words](organ-farfisa-register-words.md)):** follow-up 1 is partly done: lane-side pokes show the 15 tab, `0xC2D5A` and `0xC2D76` words carry the lane's register dependence and the `0xC2C2C` block does not; follow-up 2 is done: organ-only native Pipe is 5.0 dB under the lane (`ns4 store-program --organ-only`).

1. Farfisa: decode the tab words (ARM writer, value per tab and per drawbar) from the posts of the 10 programs; then a native tab stage, opt-in, scored on this grid.
2. Pipe: the organ-only gap is open by design in this PR. Add an organ-only native render option (silence piano and synth layers) and redo the four sounding programs; then the weight scale.
3. Percussion: read the full routine at `0x12216B..0x1222xx` (envelope state words `DM 0xB44B2..`), find which ARM message turns it on (panel edit, not recall), then trace the lane with it on (`NS4_LLE_PANEL`).
4. Hardware clip for Vox note 48 / 72 (the 0.11 dB spread) and a Farfisa single-tab clip.
