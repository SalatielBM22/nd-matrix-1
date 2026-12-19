# Master stage: the firmware output is a hard clip, not a limiter

- **Checked:** 2026-12-19 (`main` @ `origin/main` after PR #950; cloud session, no `.reference/`, no `target/fw_unpacked/`, no oracle, no hardware clips)
- **Sources:** [piano-receiver-scale](piano-receiver-scale.md) s1 (FX image listing `0x12284C..0x1228AC` master stage and `0x121321..0x121343` DAC word, VERIFIED by `tools/fx_input_path.py dac`), [firmware-parity-audit](firmware-parity-audit.md) s6 and `data/firmware-parity-audit.json` (`health`), [firmware-flag-audit](firmware-flag-audit.md) s5 and follow-up 7, `crates/nord-core/src/fx/master.rs`, `crates/nord-core/src/engine/mix.rs`.
- **Question:** The native output clamps at exactly 1.0 and 86 programs reach it under a dense chord (bean ns4-f9dk, OQ59). Does the firmware output stage limit or saturate, so that the native clamp should be a different curve?

## 1. What the firmware does at the output (already decoded)

| Stage | Behaviour | Status |
|---|---|---|
| FX input (SPORT3B copy) | NaN / Inf become 0, no multiply | VERIFIED (listing, run) |
| Master IIR | unity at DC | VERIFIED (run) |
| Master stage `0x12284C..0x1228AC` | `g = smooth(DM(0xB6518)) * DM(0xB6519) * DM(0xB651A)`; output word is the negated master-buffer sum times `g`, **clipped at `4 g`** (hard) | VERIFIED (listing, image words) |
| DAC word `0x121321..0x121343` | `word = fix(clip(2 x, 0.999)) * 2^31`, clip constant `0x3F7FBE77`; 0.5 and above all give `0x7FDF3B80` | VERIFIED (run, `fx_input_path.py dac`) |

Both firmware stages are **hard clips** (min / max against a constant). No stage in the decoded path has a knee, a gain-reduction state, a look-ahead or a tanh-like word. With `g = 0.1866` the master clip sits at `4 g = 0.7464`, above the DAC clip at float 0.4995 (DAC fraction 0.999), so the DAC clip is the one that acts.

## 2. What the native engine does

| Place | Behaviour |
|---|---|
| `fx/master.rs:92` `clamp_and_reconstruct` | Main pair after the master compressor: `clamp(-1.0, 1.0)`, counted in `clamped_frames`, then the 0.985 reconstruction one-pole |
| `engine/mix.rs:157` | Main pair is multiplied by the output trim **after** the clamp (trim range plus or minus 12 dB, 0 dB is exactly 1.0) |
| `engine/mix.rs:159` | Sub outputs 3 and 4 (`acc[2]`, `acc[3]`) skip the master bus and have **no clamp** |

Shape: hard clip, same as the firmware. Constant: 1.0 against 0.999 (0.009 dB) **if** the engine unit is the DAC fraction; that map is ASSUMED (OQ20, OQ24), so the level of the clip is not verified, only its shape. The shape question of OQ59 is answered: the engine model is the firmware's, and a limiter or soft clip would be an invention.

## 3. What the audit measured (versioned data, not re-run)

[firmware-parity-audit.json](data/firmware-parity-audit.json) `health`, 384 programs, no NaN, no Inf, no panic, no silent program:

| Test | Programs at full scale | Detail |
|---|---|---|
| 4 notes 48 55 64 72, velocity 100 | 9 (at most 30 samples each) | organ+piano 1, organ+synth 1, piano 4, piano+synth 3 |
| 11 notes 36..84, velocity 127 | 86 | organ 2, organ+piano 1, organ+piano+synth 5, organ+synth 2, piano 31, piano+synth 34, synth 11 |
| worst of the 11-note test | B3 Shade 25,134 of 262,144 samples (9.6 %), Synth Clarinet 4,322, Digi Heaven 1,502, Wooden Queen 1,282 | |

The full per-program list is in `health.stress_11_notes_v127` of the JSON (only the worst few are stored). Reproduce locally: `fw_parity_sweep` of [firmware-parity-audit](firmware-parity-audit.md) s1 (`cargo run --release -p nord-tools --bin fw_parity_sweep`, with its `--help` for the chord options).

## 4. Verdict

| Claim | Evidence | Verdict |
|---|---|---|
| The firmware output has a hard clip at DAC full scale | listing and run, s1 | proven here |
| The firmware has a limiter, compressor or soft clip **in the master output path** | none in the decoded FX stages; the Master Compressor setting is a separate FX row (`FirmwareFx::compressor`, ported) | not found in the FX image stages decoded; PNO, ORG and SMP images not scanned for one |
| The native clamp shape is wrong | the shape matches | no |
| The hot staging (86 programs at 1.0) is a master-stage problem | the engine unit to DAC fraction map is ASSUMED 1:1; the hardware clips peak at -2.9 to -11.6 dBFS at unknown recording gain and velocity | not separable: it is the level question of OQ20 and OQ24, which D331 and D334 left at the default |
| Sub outputs and the trim sit outside the clamp | `mix.rs:157-159` | true; unreachable in the default render (routing Main 1-2, trim 0 dB), reachable with a Sub route or a positive trim |

## 5. What cannot be proven without local data

| Missing measurement | Why it matters | Local command |
|---|---|---|
| PNO, ORG and SMP images (not only FX) searched for a gain-reduction or saturation word | closes "no master limiter" for the whole chain | `cargo run --release -p nord-core --bin ns4 -- inspect <container> --verify --unpack target/fw_unpacked`, then `python tools/fw_dsp_scan.py target/fw_unpacked/<image>.bin --window 0x10000` and a search of the SHARC listing (`nord-sharc` disassembler) for `MIN`/`MAX` against a constant and for `LOG2`/`EXP2` pairs near the output words `0xC04D8`, `0xC04E0` |
| Clip constant on the oracle with the 4-note and 11-note chords | confirms 0.999 against the engine 1.0 on a real dense mix | `python tools/fx_input_path.py FX/core1_sram.bin dac --level 0.5` and again with `--level 4.0` (both expected `0x7FDF3B80`) |
| Which outputs the DAC word covers (Sub 3-4) and whether the trim is before or after the clip | decides the Sub and trim gap | trace of the DAC word build for all four output words (`0xC04D8..`, `0xC04E0..`) in `sharc-org` |
| Hardware clip of a dense chord at a known velocity | only this separates staging from a missing stage | one recording of a held 4-note chord (48 55 64 72, velocity 100) on a program that reaches 1.0 here (B3 Shade, Patch Fields), levels read against a known-gain input |
| 384-program sweep with the bank (no new peak, no new silence) | D22 guard for any change | `cargo run --release -p nord-tools --bin program_sweep` and `tools/synth_validate.py` |

## Implications

- No limiter, no soft clip, no change to the default render: nothing in the firmware supports one (D338).
- The clamp stays as the model of the DAC hard clip. The counter `clamped_frames` keeps the over-range visible.
- The 86-program count is a statement about the engine unit (OQ20, OQ24), not about the clamp.

## Follow-ups

1. Run the local searches of s5 and record the result here; if a limiter word is found, reopen D338.
2. Decide the Sub output and positive-trim clip after the DAC word trace (s5, row 3); it changes no default render.
3. Hardware chord clip at known velocity to separate staging from a missing stage.
