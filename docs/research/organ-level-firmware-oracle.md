# Organ level against the firmware oracle at a settled swell: Vox lane-to-DAC is exact, Farfisa is not

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 (`.exe` at offset `0x79CB30`, 4,037,080 bytes, fnv1a64 `5fd75f195e3671be` reproduced), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes), `lle_golden --scenario pno-key` (`cargo +1.100.0`, `CARGO_TARGET_DIR=target/ci1100`), `ns4 render-patch`, `tools/organ_level_census.py` (this PR), `tools/arm_bulk_tables.py capture` (boot log). Builds on [organ-level-per-engine](organ-level-per-engine.md), [organ-vox-level](organ-vox-level.md), [lle-amp-stage](lle-amp-stage.md) addenda 9 to 14, [pipe-video-gap](pipe-video-gap.md).
- **Question:** which stage explains the Vox level residual (RMS +4.9 dB with the tone word; LLE host 10.4 dB under the Vox clip), and what do the oracle and the native core say for Farfisa and Pipe at one common, settled run length?

Tags follow `.agents/rules/provenance-in-code.md`. Convention of `compare_core_lle.py`: mono, RMS over 0.0875 to 0.2375 s after the first sound, note 60, velocity 100, DAC terms (`x` + 6.02 dB; lane to DAC `0.3732` = -8.56 dB).

## 1. Short answer

Scope: two Vox programs, note 60, velocity 100, boot pedal 100, held window above, FX off on the native side. Raw numbers: [data/organ-level-firmware-oracle.json](data/organ-level-firmware-oracle.json).

| # | Finding | Tag |
|---|---|---|
| 1 | Native `--organ-level chain --organ-fx off` minus the LLE lane to DAC (boot swell word removed) is **-0.02 dB on Vintage Vox J3** and **+0.04 dB on Vox DC5**, both within 0.05 dB. On these two programs the lane-to-DAC level is the verified chain; the run found no further Vox level word between lane and DAC. A run verifies a delta on these programs, not that no such word exists elsewhere. | VERIFIED (J3: host measured); EMPIRICAL (DC5: host derived as lane - 8.56 dB, so not independent of the J3 constant) |
| 2 | The boot swell word ramps. Vintage Vox J3 lane, plain run, 6,000 / 9,000 / 12,000 / 18,000 / 24,000 ticks: **-38.68 / -34.97 / -33.48 / -33.42 / -33.51 dBFS**. Settled is shown on this one program; 12,000 ticks is within 0.1 dB of 18,000 and 24,000. Lane at 9,000 against 12,000 ticks (install run): Vox J3 1.15 dB low, Farfisa II 1.78, Tiny Transistor 1.56, B3 Old Forest 1.71; so the 9,000 tick census [organ-level-per-engine](organ-level-per-engine.md) carries a **1.1 to 1.8 dB** LLE-low bias on these five rows (plain-run Vox J3: 1.49). `organ_level_census.py` now defaults to 12,000 ticks and removes the previous WAVs before a run (a failed run used to be read as the previous one). | VERIFIED (runs, section 3) |
| 3 | `arm/boot_log.jsonl` of `tools/arm_bulk_tables.py capture` is needed: without it B3 Old Forest and the Farfisa programs were silent on `pno1` here, and the Vox J3 lane read -29.33 instead of -33.48 dBFS at 12,000 ticks. | VERIFIED (runs) |
| 4 | The Vox clip gap of [lle-amp-stage](lle-amp-stage.md) addendum 11 (4.15 dB pedal word plus a 6.2 dB residual after subtracting the clip-equivalent level) is unchanged. The residual is what is left after a clip offset; this PR does not locate it. | EMPIRICAL (clip) |
| 5 | Farfisa: native chain minus LLE (swell removed) is +8.7 dB (Farfisa II) and +10.1 dB (Tiny Transistor) at 12,000 ticks (+10.5 / +11.7 at 9,000). With n = 2 this is a lead, not a verdict. | EMPIRICAL (n = 2) |
| 6 | Pipe: not decidable here. Cathedral Pipes and Rehearsal Pipes are the only two of 12 factory Pipe programs that sound on `pno1`; their native renders hold other layers (+6.7 and +16.7 dB are not organ-only). The +14.4 dB Legacy bus over the ARM weight unit stays open. | OPEN |

## 2. Reproduce (every path is relative to the repository root; `.reference/` and `target/` are git-ignored)

```bash
# 1. container (v1.66): unzip into a fresh directory, cut, check
mkdir -p .reference/os166x && python3 -I -c "import zipfile;zipfile.ZipFile('.reference/os1.66.zip').extractall('.reference/os166x')"
python3 -I - <<'PY'
d = open(".reference/os166x/Update Nord Stage 4 OS v1.66.exe", "rb").read()
c = d[0x79CB30:0x79CB30 + 4037080]
h = 0xcbf29ce484222325
for b in c: h = ((h ^ b) * 0x100000001b3) & (2**64 - 1)
assert hex(h) == "0x5fd75f195e3671be"
open(".reference/container166.bin", "wb").write(c)
PY
# 2. build, unpack, DSP images
export CARGO_TARGET_DIR=target/ci1100
cargo +1.100.0 build --release -p nord-core --bin ns4 && cargo +1.100.0 build --release -p nord-tools --bin lle_golden
target/ci1100/release/ns4 inspect .reference/container166.bin --verify --unpack target/fw_unpacked
D=.reference/lle166; mkdir -p $D/img $D/arm target/oled
uv run python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out $D/img
for p in "0 FX" "1 PNO" "2 ORG"; do set -- $p; uv run python tools/ns4_dsp_ldr.py $D/img/dsp_image_$1_$2.bin --sram $D/$2; done
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin $D/arm/
# 3. ARM boot state, base EEPROM, boot log (about 2.5 minutes)
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out $D/arm/eeprom.bin
uv run --with unicorn --with capstone python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk
cp target/bulk/boot_log.jsonl $D/            # lle_golden reads DIR/boot_log.jsonl, not DIR/arm/ (organ-level-lle-grid.md s2)
# 4. factory programs (the .ns4b is a zip; download URL in AGENTS.md "Local reference data")
python3 -I -c "
import zipfile
z = zipfile.ZipFile('.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b')
[z.extract(i, '.reference/programs') for i in z.namelist() if i.startswith('Program/')]"
# 5. Vintage Vox J3 (install run: lane + host), native and LLE inside the tool
uv run python tools/organ_level_census.py --ns4 target/ci1100/release/ns4 --lle target/ci1100/release/lle_golden \
  --lle-dir $D --base-eeprom $D/arm/eeprom.bin --programs-root .reference/programs --work .reference/work \
  --entry "Program/Bank A/Vintage Vox J3.ns4p" --ticks 12000
# 6. Vox DC5 hits the per-pass step limit with the install: plain run, host = lane - 8.56 dB
uv run python tools/organ_level_census.py --plain-lle --ns4 target/ci1100/release/ns4 --lle target/ci1100/release/lle_golden \
  --lle-dir $D --base-eeprom $D/arm/eeprom.bin --programs-root .reference/programs --work .reference/work \
  --entry "Program/Bank F/Vox DC5.ns4p" --ticks 12000
```

What the tool runs (so the numbers can be checked by hand), per program `P`:

```bash
# native operand: P with the organ FX off, one note, held RMS over 0.0875..0.2375 s after the first sound
target/ci1100/release/ns4 store-program P work/nofx.ns4p --organ-fx off
target/ci1100/release/ns4 render-patch work/nofx.ns4p --note 60 --velocity 100 --frames 24000 --hold 12000 \
  --tone-source vox --organ-level chain --wav work/chain_nofx.wav       # Vox; B3: b3wheels, Farfisa: farfisa
# LLE operand
python3 tools/make_program_eeprom.py $D/arm/eeprom.bin P $D/arm/eeprom-organ.bin
NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 \
  target/ci1100/release/lle_golden --dir $D --scenario pno-key --ticks 12000 --wav work/out    # no env for --plain-lle
```

Lane files are `work/out/*_pno1.wav`, host `*_fx1.wav` (DAC = host + 6.0206 dB). Delta = `chain_nofx - host_dac - 4.1537`. The run-length sweep is the same `lle_golden` line without the `NS4_LLE_*` variables and with `--ticks N`, lane `*_pno1.wav`.

## 3. Results (one run each, `--ticks 12000`, dBFS)

| Program (engine) | native `chain`, FX off | LLE lane | LLE host DAC | native minus LLE, swell removed | Tag |
|---|---|---|---|---|---|
| Vintage Vox J3 (Vox, install run) | -37.88 | -33.45 | -42.01 | **-0.02** | VERIFIED |
| Vox DC5 (Vox, plain run, host derived) | -42.11 | -37.75 | -46.31 | **+0.04** | EMPIRICAL (derived host) |
| Farfisa II (Farfisa) | -13.77 | -21.97 | -26.64 | +8.71 | EMPIRICAL |
| Tiny Transistor (Farfisa) | -12.77 | -18.50 | -27.07 | +10.14 | EMPIRICAL |
| B3 Old Forest (B3, native without the Leslie lane) | -33.60 | -20.44 | -23.78 | -13.97 | EMPIRICAL (Leslie not in this native operand, [b3-leslie-fir-accel](b3-leslie-fir-accel.md)) |
| Cathedral Pipes (Pipe2 + sample) | -26.87 | -27.32 | -37.69 | +6.67 | not like-for-like |
| Rehearsal Pipes (Pipe1 + other layers) | -20.28 | -30.79 | -41.16 | +16.72 | not like-for-like |

Swell removed: native minus host DAC minus `SWELL_BOOT_DB` (4.1537, pedal 100 against neutral 1.0). The native operand uses the neutral swell. The lane-to-DAC step is `0.1866 x 2 = 0.3732` (-8.56 dB, [lle-amp-stage](lle-amp-stage.md) addendum 9); on J3 the measured host sits 8.56 dB under the lane.

## Implications

- For Vintage Vox J3 and Vox DC5 the native chain agrees with the firmware lane to DAC within 0.05 dB at note 60, velocity 100. The clip residual stays unexplained; `VOX_BUS_GAIN = 1.7` (D292) stays an EMPIRICAL clip fit.
- Quote per-engine census numbers only at 12,000 ticks or more.
- Farfisa shows a possible native-over-firmware gap of about +9 to +10 dB (n = 2); B3 and Pipe operands here are not like-for-like.

## Follow-ups

Update 2026-12-21: items 2 to 4 below were measured in [organ-level-lle-grid](organ-level-lle-grid.md) (Farfisa 10 programs, Pipe 4 sounding, percussion reader, Vox 7 programs: within 0.11 dB, not 0.05 dB on the whole grid); the `arm/boot_log.jsonl` path of step 3 above is `DIR/boot_log.jsonl`.

1. Hardware clip: Vox single note, pedal at 127, amp off then on, with a recording-gain reference.
2. Farfisa: why `--organ-level` is ignored on the Farfisa bus; more sounding Farfisa programs before any port.
3. Pipe: organ-only native render (other sections off) of Cathedral Pipes and a second Pipe program; then the weight scale (Legacy +14.4 dB over `127 * 1008 * 2^-23`) and a Pipe-only clip.
4. Percussion consumer of `DM 0xB44B6..0xB44C0` / `0xB44EB`, Farfisa state, B3 Bass tables: not investigated in this PR.
