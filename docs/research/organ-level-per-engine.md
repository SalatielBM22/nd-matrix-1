# Organ level per engine against the firmware lane: no `K` in the firmware path (negative)

- **Checked:** 2026-12-16
- **Sources (local, never committed):** `tools/organ_level_census.py` (this PR) on `main` at `003ca627d`: `ns4 render-patch` (release, `cargo +1.100.0`) and `lle_golden --scenario pno-key --ticks 9000` with `NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_FIR_ACCEL=1`, `NS4_LLE_CORE_ALIAS=pno1:pno2`, `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`; factory bank programs of the 26 `pno1` organ entries of [chain-tap-census](chain-tap-census.md) (`data/chain-tap-census.csv`); `docs/research/data/organ-level-census.json` (numbers only, D20). Builds on [organ-output-law](organ-output-law.md) s4, s6, [lle-amp-stage](lle-amp-stage.md) addenda 9 to 14, [b3-leslie-fir-accel](b3-leslie-fir-accel.md) s4, PR 890 (superseded by this note), D85, D106, D113, D189, D292.
- **Question:** the only oracle is the firmware (LLE, no hardware clips). Does the firmware path carry the organ level `K = 2.8` (+8.9 dB) for any engine (B3, Vox, Pipe, Farfisa, Bass)? If a word defines an engine level, implement it opt-in.

Tags per `.agents/rules/provenance-in-code.md`. Convention of `tools/compare_core_lle.py`: mono mix, RMS over 0.0875 to 0.2375 s after the first sound (onset: first 2 ms frame within 30 dB of the peak frame), note 60 velocity 100; LLE host word `x` in DAC terms (`x` + 6.02 dB).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Vox: the firmware lane reproduces the verified chain with no `K`.** Native `--organ-level chain` (1.6 x 1.3 x 0.3732, organ FX off) minus LLE host DAC, after removing the boot swell word (pedal 100 = `0.6199`, +4.15 dB; the native chain uses the neutral swell): **+0.6 dB mean, +0.9 median, sd 1.6 (n = 4)**. The native Vox default (`VOX_BUS_GAIN = 1.7`, D292) is **+11.8 dB** over the LLE host (sd 0.8) | EMPIRICAL (4 of 7 Vox programs; 3 hit the `pno1` step limit) |
| 2 | **B3: no `K` either, but a program-dependent spread.** Same measure: **-3.5 dB mean, -4.3 median, sd 6.0 (n = 16)**, range -12.5 to +10.9; the native default (`K` path) is **+14.1 dB mean** over the LLE host (sd 3.8). The spread follows program features the single-note native chain does not model alike (rotary on or off, percussion, key-down weights, split), not an engine gain | EMPIRICAL (16 of 16 B3 programs) |
| 3 | **Farfisa: the native level ignores the organ level law and is +11 dB over the firmware lane.** `--organ-level legacy`, `firmware` and `chain` give the identical render (RMS `0.1458` on Farfisa II, three runs); chain minus LLE host (swell corrected) is **+11.1 dB (n = 2, sd 0.6)**; default `+11.7` dB | EMPIRICAL (n = 2); the law not reaching the Farfisa bus is a code observation, not traced |
| 4 | **Pipe and Bass: no LLE data.** The one Pipe2 program (Cathedral Pipes) and 3 Vox hit the per-pass step limit when all 18 PNO1 slots are installed (as in [b3-leslie-fir-accel](b3-leslie-fir-accel.md) s4); none of the 26 programs is B3 Bass or a Pipe1 | EMPIRICAL |
| 5 | **No word defines a per-engine level or `K`.** Native default minus LLE host is `+14.1` (B3), `+11.8` (Vox), `+11.7` (Farfisa) dB: about the same offset, i.e. `K` (+8.9 dB) plus the swell word (+4.15 dB) minus a small engine residual. The firmware run, which sends the ARM words of the program, shows `0.776` (chain) as the whole lane-to-DAC gain for Vox. Combined with D85, D106, D189 (images, 96k ARM writes, recall diff: no `2.8`, `0.21875`, `1/0.21875`, no per-engine ARM gain) `K` is not a firmware word of the organ lane | VERIFIED (run, scans of earlier notes), EMPIRICAL (this table) |

## 2. Per engine table

Columns are native minus LLE host in DAC terms (dB), mean / median / sd over the programs with an LLE sample. `chain` = `--tone-source <engine> --organ-level chain`; `nofx` = the same on a copy with `--organ-fx off` (the LLE lane is taken before the program FX); `sw` = `nofx` minus the boot swell word 4.154 dB; `def` = default flags (K path; Vox 1.7). Source: [organ-level-census.json](data/organ-level-census.json).

| Engine | LLE programs (of the `pno1` set) | chain | chain nofx | **chain nofx sw** | def |
|---|---|---|---|---|---|
| B3 | 16 of 16 | +2.2 / +0.3 / 5.6 | +0.7 / -0.2 / 6.0 | **-3.5 / -4.3 / 6.0** | +14.1 / +13.2 / 3.8 |
| Vox | 4 of 7 | +4.9 / +5.0 / 0.8 | +4.8 / +5.0 / 1.6 | **+0.6 / +0.9 / 1.6** | +11.8 / +11.8 / 0.8 |
| Farfisa | 2 of 2 | +13.1 / +13.1 / 1.6 | +15.2 / +15.2 / 0.6 | **+11.1 / +11.1 / 0.6** | +11.7 / +11.7 / 0.6 |
| Pipe1 / Pipe2 | 0 of 1 | n/a | n/a | n/a | n/a (native default minus chain `+4.1`) |
| B3 Bass | no program in the set | | | | |

The Vox row also checks the earlier single-program result ([lle-amp-stage](lle-amp-stage.md) addendum 11: the LLE and the native `chain` agree once the pedal is the same) on four programs.

## 3. What was searched in the firmware, and eliminated

| Place | Result | Source |
|---|---|---|
| Lane mixer `0x121824` (PNO core 1), records `DM 0xB300F..0xB305A` | the lane is `input * send gain` per record; the send words are ARM-set (rotary routing batch of pass 211); the same 1.0 or 1.3 dry value for every engine | [b3-leslie-lane-mixer](b3-leslie-lane-mixer.md), [b3-leslie-send-gains](b3-leslie-send-gains.md) |
| Organ chain words `0xB2ECF/D0`, `0xB2EDE/DF` and the second word `0xB2FF0/1` | `1.6 (v/127)^2` and `1.3` in every organ program, same senders, no per-engine gain | D189, [organ-output-law](organ-output-law.md) s6.4 |
| Boot swell word `0x95B42` / `0x95FD1` | `520 v^2 2^-23` at pedal 100 for every engine; CC 4 moves the lane exactly as the law | [lle-amp-stage](lle-amp-stage.md) addendum 12 |
| ARM write log (96,111 writes) and captured recalls | no organ gain word that differs between engines; nothing within 1 % of 2.8, 2.729, 4.571, 0.21875, 0.357 | D106, D189 |
| DSP images (FX, PNO, ORG) and ARM code | no `2.8` word (only inside interpolation tables), no `0.21875`, no `1/0.21875` | D85, [organ-output-law](organ-output-law.md) s6.1 |
| LLE lane to DAC | master `0.1866`, `fix(clip(2 x))`: the same `0.3732` for every engine; this census: Vox lane within 0.6 dB of the chain | [lle-amp-stage](lle-amp-stage.md) addenda 6 to 12, this note |
| Send gains `DM 0xB2FFA..` and FX core 2 | FX core 2 receives nothing from the ARM about the program and stays inert; with a forced feed it only copies the lane | [lle-amp-stage](lle-amp-stage.md) addenda 13, 14, PR 894 |

New in this note: the per-engine, program-wide measurement (26 programs, three native variants) of the lane-to-DAC level against the firmware. It removes the possibility that one engine hides a gain the single-program runs missed, for Vox and B3.

## 4. Why this is negative, and what it leaves

- `K` has no firmware word. The only oracle (the firmware lane, run with the program's ARM words) gives the `chain` level for Vox and, within a program-dependent spread, for B3. A `K` of +8.9 dB (default) puts the native render 12 to 14 dB over the LLE host in every engine.
- This does not refute the clip fits (D85, D113): the hardware clips are louder than the lane through a term the LLE does not produce (FX core 2 inert, the gated Vox unit stage, the recording gain or the real pedal), see [lle-amp-stage](lle-amp-stage.md) addendum 14. With the firmware as the only oracle, `K` is a clip fit and cannot be verified here. It stays EMPIRICAL; no default changes (D22), and the B3Wheels flip of D225 stays with its owner.
- No code change to the engine: with no word found there is nothing to implement opt-in. The Farfisa level (finding 3) is a real native-versus-firmware gap but n = 2 and the Farfisa processor weights are measured (EMPIRICAL, [organ-farfisa-bass](organ-farfisa-bass.md) s8), so a port needs the full Farfisa lane comparison first.

## Implications

`K = 2.8` is an empirical, clip-derived scale that the firmware does not contain, for every engine measured. The opt-in `--organ-level chain` is the firmware-faithful level (Vox +0.6 dB, B3 -3.5 dB median -4.3 against the LLE host with the boot pedal). The census tool is in the repo for reruns.

## Follow-ups

1. Farfisa: the organ level law does not reach the default Farfisa bus (three identical renders; `sum_farfisa_keys` in `farfisa_keys.rs` applies it, so the default bus path is a different one, not traced here); compare the native Farfisa lane with the LLE lane on more programs (only Farfisa II and Tiny Transistor sound in the LLE) and decide the unit.
2. B3 spread (sd 6 dB): split the 16 programs by rotary, percussion and split zone to see which feature carries it (candidates: the Leslie lane after the native tail, D306).
3. Pipe and B3 Bass: the step limit with 18 installed slots blocks `pno1` for Pipe2 and 3 Vox programs; a lighter install (`NS4_LLE_FX_INSTALL` with fewer slots) or a higher step limit would give the Pipe point.
4. Close FX core 2's hardware input (PR 894): the only place left where a term between the lane and the clips can live.

## Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-organk'
cargo +1.100.0 build --release -p nord-tools --bin lle_golden
cargo +1.100.0 build --release -p nord-core --bin ns4
uv run python tools/organ_level_census.py --ns4 C:\tmp\target-organk\release\ns4.exe `
  --lle C:\tmp\target-organk\release\lle_golden.exe --lle-dir DIR --base-eeprom DIR\arm\eeprom.bin `
  --programs-root factory_programs --work WORK --json out.json
```

`DIR` is a golden directory with the unpacked images (`FX/`, `PNO/`, `ORG/`, `SMP/`, `SY/`, `arm/`), as in [lle-fx-stage-install](lle-fx-stage-install.md).
