# Organ level against the firmware oracle at a settled swell: Vox lane-to-DAC is exact, Farfisa is not

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 (`.exe` at offset `0x79CB30`, 4,037,080 bytes, fnv1a64 `5fd75f195e3671be` reproduced), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes), `lle_golden --scenario pno-key` (`cargo +1.100.0`, `CARGO_TARGET_DIR=target/ci1100`), `ns4 render-patch`, `tools/organ_level_census.py` (this PR), `tools/arm_bulk_tables.py capture` (boot log). Builds on [organ-level-per-engine](organ-level-per-engine.md), [organ-vox-level](organ-vox-level.md), [lle-amp-stage](lle-amp-stage.md) addenda 9 to 14, [pipe-video-gap](pipe-video-gap.md).
- **Question:** which stage explains the Vox level residual (RMS +4.9 dB with the tone word; LLE host 10.4 dB under the Vox clip), and what do the oracle and the native core say for Farfisa and Pipe at one common, settled run length?

Tags follow `.agents/rules/provenance-in-code.md`. Convention of `compare_core_lle.py`: mono, RMS over 0.0875 to 0.2375 s after the first sound, note 60, velocity 100, DAC terms (`x` + 6.02 dB; lane to DAC `0.3732` = -8.56 dB).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The Vox lane-to-DAC level is exact: native `--organ-level chain --organ-fx off` minus the LLE lane (swell word removed) is -0.02 dB (Vintage Vox J3) and +0.04 dB (Vox DC5).** No organ output-level stage and no Vox level word is missing in the firmware path. | VERIFIED (run, section 3) |
| 2 | **The boot swell word ramps: the lane is 5 dB low at 6,000 ticks, 1.5 dB low at 9,000 and settled (+-0.1 dB) from 12,000 ticks.** The census of [organ-level-per-engine](organ-level-per-engine.md) ran 9,000 ticks, so its LLE operands are 1.1 to 1.7 dB too low and its native-minus-LLE columns 1.1 to 1.7 dB too high (Vox +0.6 mean there, -0.0 here). `organ_level_census.py` now defaults to 12,000 ticks and deletes the old WAVs before a run (a failed run used to be read as the previous one). | VERIFIED (run) |
| 3 | **The `arm/boot_log.jsonl` of `tools/arm_bulk_tables.py capture` is required.** Without it B3 and Farfisa programs are silent on `pno1` and Vox reads a different swell state. | VERIFIED (run) |
| 4 | **Vox clip gap stays 4.15 dB (pedal 100 against 127) plus a 6.2 dB residual that the firmware does not contain.** The two terms of [lle-amp-stage](lle-amp-stage.md) addendum 11 are reproduced; the oracle adds nothing, so only a hardware clip with a known pedal and a single note (or the amp off) can split the 6.2 dB. | EMPIRICAL (clip) |
| 5 | **Farfisa: native chain minus LLE (swell removed) is +8.7 dB (Farfisa II) and +10.1 dB (Tiny Transistor)** at 12,000 ticks (+10.5 / +11.7 at 9,000). The native `--organ-level` law does not reach the Farfisa bus (`legacy`, `firmware`, `chain` render identically). | EMPIRICAL (n = 2) |
| 6 | **Pipe: not decidable here.** Of 12 factory Pipe programs only Cathedral Pipes and Rehearsal Pipes sound on `pno1`, and both hold other layers (sample, synth) in the native render, so native minus lane is +6.7 and +16.7 dB with a non-organ share. An organ-only native render needs the other sections off (`global.section_enable`, not available through `store-program`). The +14.4 dB Legacy bus over the ARM weight unit is therefore unresolved. | OPEN |

## 2. Reproduce

```bash
# images (v1.66): unzip the update in its own empty directory, cut the container, unpack
python3 -I -c "import zipfile;zipfile.ZipFile('.reference/os1.66.zip').extractall('SCRATCH/os166')"
# container = bytes [0x79CB30, +4037080) of the .exe, fnv1a64 5fd75f195e3671be
export CARGO_TARGET_DIR=target/ci1100
cargo +1.100.0 build --release -p nord-core --bin ns4 && cargo +1.100.0 build --release -p nord-tools --bin lle_golden
target/ci1100/release/ns4 inspect .reference/container166.bin --verify --unpack target/fw_unpacked
D=.reference/lle166; mkdir -p $D/img $D/arm
uv run python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out $D/img
for p in "0 FX" "1 PNO" "2 ORG"; do set -- $p; uv run python tools/ns4_dsp_ldr.py $D/img/dsp_image_$1_$2.bin --sram $D/$2; done
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin $D/arm/
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/oled/eeprom.bin
cp target/oled/eeprom.bin $D/arm/eeprom.bin
uv run --with unicorn --with capstone python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk
cp target/bulk/boot_log.jsonl $D/arm/
# programs: python -I zipfile extract of 'Program/' from the .ns4b into .reference/programs
uv run python tools/organ_level_census.py --ns4 target/ci1100/release/ns4 --lle target/ci1100/release/lle_golden \
  --lle-dir $D --base-eeprom $D/arm/eeprom.bin --programs-root .reference/programs --work SCRATCH/census --only "Vintage Vox"
# Vox programs that hit the step limit with the install: --plain-lle (lane only; host = lane x 0.3732)
uv run python tools/organ_level_census.py --plain-lle --entry "Program/Bank F/Vox DC5.ns4p" ...
```

## 3. Results (one run each, `--ticks 12000`)

| Program (engine) | native `chain`, FX off | LLE lane | LLE host DAC | native minus LLE, swell removed | Tag |
|---|---|---|---|---|---|
| Vintage Vox J3 (Vox) | -37.88 | -33.45 | -42.01 | **-0.02** | VERIFIED |
| Vox DC5 (Vox, plain run, host = lane - 8.56) | -42.11 | -37.75 | -46.31 | **+0.04** | VERIFIED |
| Farfisa II (Farfisa) | -13.77 | -21.97 | -26.64 | +8.71 | EMPIRICAL |
| Tiny Transistor (Farfisa) | -12.77 | -18.50 | -27.07 | +10.14 | EMPIRICAL |
| B3 Old Forest (B3, native without the Leslie lane) | -33.60 | -20.44 | -23.78 | -13.97 | EMPIRICAL (Leslie not modelled in this operand, [b3-leslie-fir-accel](b3-leslie-fir-accel.md)) |
| Cathedral Pipes (Pipe2 + sample) | -26.87 | -27.32 | -37.69 | +6.67 | not like-for-like |
| Rehearsal Pipes (Pipe1 + other layers) | -20.28 | -30.79 | -41.16 | +16.72 | not like-for-like |

Swell removed: native minus host DAC minus `SWELL_BOOT_DB` (4.154, pedal 100 against the neutral 1.0).

Run length (Vintage Vox J3, `lle_golden --scenario pno-key --ticks N --wav DIR`, lane `*_pno1.wav`, dBFS): 6,000 **-38.68**, 9,000 **-34.97**, 12,000 **-33.48**, 18,000 **-33.42**, 24,000 **-33.51**. The documented -33.45 of [organ-vox-level](organ-vox-level.md) is the settled value.

## Implications

- Vox is closed on the firmware side: lane, chain words, swell and DAC step are reproduced to 0.05 dB on two programs. The remaining 6.2 dB to the clip is not in the firmware path (program FX, performer pedal, recording gain). The `VOX_BUS_GAIN = 1.7` default (D292) stays an EMPIRICAL clip fit.
- The earlier per-engine census numbers carry a 1.1 to 1.7 dB run-length bias; rerun them at 12,000 ticks before quoting.
- Farfisa is the one engine with a clear native-over-firmware gap (about +9 to +10 dB).

## Follow-ups

1. Hardware clip: Vox single note, pedal at 127, amp off then on, with a recording-gain reference (splits the 6.2 dB).
2. Farfisa: trace why `--organ-level` is ignored on the Farfisa bus (`farfisa_keys.rs` applies it, the default bus path does not) and port the chain law opt-in once n >= 4 programs agree; needs more sounding Farfisa programs.
3. Pipe: an organ-only native render (sections off) of Cathedral Pipes and a second Pipe program, then the lane comparison gives the weight scale (Legacy +14.4 dB over `127 * 1008 * 2^-23`); also a Pipe-only hardware clip.
4. Percussion consumer of `DM 0xB44B6..0xB44C0` / `0xB44EB`: not investigated in this PR.
5. Farfisa state and B3 Bass tables: not investigated beyond the level row.
