# Ablation of `--synth-osc-env-morph` against the ORG core 2 oracle

- **Checked:** 2026-12-17 (base `main` @ `b44122530`, OS v1.66).
- **Sources (local, never committed):** `target/DSP/dsp_image_2_ORG.bin` (ORG core 2, flat SRAM via `tools/ns4_dsp_ldr.py --sram`), `target/fw_unpacked/bank0_{CODE,SRAM}.bin` and `target/oled/eeprom.bin` (ARM recall captures, `tools/arm_dsp_capture.py one`), the 9 factory programs with an Osc Env Amount (`factory_programs/Program`), `sharc-sys` and `synth_e2e_native` built from this branch. Committed: [synth-osc-env-pitch-traces.csv](data/synth-osc-env-pitch-traces.csv), [synth-osc-env-pitch-layers.csv](data/synth-osc-env-pitch-layers.csv). Background: D206, D213, D217, D222, D311, [synth-osc-env-pitch](synth-osc-env-pitch.md), [default-flip-audit](default-flip-audit.md).
- **Question:** against the firmware, is the native render with `--synth-osc-env-morph` closer than without it, per program and in total, and is the evidence enough to propose flipping the default? Nothing was flipped.

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. What is compared (and what is not)

The flag changes the audio only on layers with Env To Pitch set and a non-zero Osc Env Amount (13 layers in 9 factory programs): the pitch excursion becomes `48 * word * level` semitones instead of +/-12 st linear, and the osc envelope decay stops at 0.5. Other layers are not expected to change (the flag is gated on Env To Pitch and on the firmware morph slot); this was not re-rendered here, run `program_sweep` over the 384 programs before a flip. The reference is the **LLE oscillator stage**: the real ORG core 2 SHARC image driven with the real ARM recall stream of each program (same oracle as D217 / D222), measured as the pitch of the oscillator output against the amount-0 run. Metric: mean absolute pitch error in semitones over 6 times (10, 20, 40, 80, 160, 250 ms), per layer, then the mean over layers.

**Not measured:** the whole-program audio through the full LLE engine (ARM0 + all DSP cores to the host buffer). The ORG core 2 voice of an analog synth layer ends in its channel record and every output lane stays silent ([synth-e2e-oracle-vs-native](synth-e2e-oracle-vs-native.md) s1), so the full engine gives no level or spectrum reference for these programs, and there is no hardware clip of any of the 9 programs. The ablation is therefore a pitch-law ablation against the oracle stage.

## 2. Reproduce

```bash
export CARGO_TARGET_DIR=C:/tmp/osc_target S=C:/tmp/osc_abl T=C:/tmp/osc_target/release
cargo +1.100.0 build --release -p nord-sharc --bin sharc-sys -p nord-tools --bin synth_e2e_native
uv run python tools/ns4_dsp_ldr.py target/DSP/dsp_image_2_ORG.bin --sram $S/org
# 9 captures (48 s each): arm_dsp_capture.py one <CODE> <SRAM> --eeprom target/oled/eeprom.bin --out $S/caps_raw "<program.ns4p>"
# copy them to $S/caps/progs__<Name>.txt.gz, the 9 programs to $S/progs/
uv run --with unicorn python tools/synth_osc_env_pitch.py trace --sharc-sys $T/sharc-sys.exe \
  --image $S/org/core2_sram.bin --programs $S/progs --captures $S/caps \
  --native $T/synth_e2e_native.exe --root . --scratch $S/work --out $S/trace.csv   # 4 min 53 s
git show HEAD:docs/research/data/synth-osc-env-pitch-traces.csv | cmp - "$S/trace.csv"   # exit 0, no output
uv run python tools/synth_osc_env_ablation.py "$S/trace.csv" \
  --exclude "Cinema Rise:A" --exclude "Circus Box:A" --exclude "Lyle Lead J3:B" --exclude "Bounce Clav:B"
```

The fresh `trace.csv` is **byte-identical** to the committed blob `synth-osc-env-pitch-traces.csv` of 2026-11-22 (the `cmp` line above, run on 2026-12-17, exit 0, 78 rows; a Windows checkout with CRLF differs only in line endings): the oracle and both native renders are deterministic and nothing since D222 changed them. The table below is `tools/synth_osc_env_ablation.py` (tests: `tools/tests/test_synth_osc_env_ablation.py`) on that file. "on" = `native_fw_st` (flag on), "off" = `native_lin_st` (default).

## 3. Result: mean absolute pitch error against the oracle, semitones

| Program | Layer | Peak oracle excursion | Error on | Error off | on - off |
|---|---|---|---|---|---|
| Wooden Queen | A | 11.04 | 0.098 | 10.867 | **-10.768** |
| Cinema Rise | B | 2.25 | 0.075 | 1.160 | -1.085 |
| Cinema Rise | C | 2.96 | 0.065 | 0.830 | -0.765 |
| Saw Horn | A | 0.20 | 3.202 | 3.670 | -0.468 |
| Bounce Clav | A | 0.08 | 0.018 | 0.065 | -0.047 |
| Detuned Fanfare | A | 0.05 | 0.012 | 0.058 | -0.047 |
| Detuned Fanfare | B | 0.01 | 0.007 | 0.045 | -0.038 |
| OB Fanfare | A | 0.05 | 3.202 | 3.225 | -0.023 |
| Trumpet Synth | A | 0.31 | 0.073 | 0.088 | -0.015 |
| **Mean, 9 resolved layers** | | | **0.750** | **2.223** | **-1.473** |
| **Mean, 3 audible layers (oracle excursion >= 0.5 st)** | | | **0.079** | **4.286** | **-4.207** |

Excluded (the oracle trace is unusable, `--exclude`):

| Layer | Why excluded | Held-level evidence instead |
|---|---|---|
| Cinema Rise A (amount -38) | the windowed estimator fails on the noisy pad (oracle reads +40 st; [synth-osc-env-pitch](synth-osc-env-pitch.md) s4) | held level 1 / 0.5: oracle -15.27 / -7.62 st, flag-on law `48 word level` -15.22 / -7.61 (VERIFIED, layers CSV); flag off is linear -38/60 * 12 = -7.6 st at level 1, 7.7 st away (derived, not rendered) |
| Circus Box A (amount -11) | estimator reads silence / noise | held level 1 / 0.5: oracle -0.69 / -0.34 st, flag-on -0.69 / -0.35; both modes within 0.7 st of each other, inaudible |
| Bounce Clav B (amount -4) | silent in the oracle voice record, so its zero `oracle_st` is a missing measurement, not a measured zero (Greptile review of this PR) | held-level law: no signal, 0.06 st at most if it sounded; unverified |
| Lyle Lead J3 B (amount +21) | silent in the oracle voice record (layer enable not decoded) | native plays 1.74 st with the flag on (`err on` 1.815 against 0.688 off if the hardware layer is silent); whether the layer sounds on hardware is open |

Saw Horn A and OB Fanfare A show 3.2 st in both columns: a 19 st estimator jump on the unison saw spectrum at the 80 ms window in the native render (documented in synth-osc-env-pitch s4), not a pitch event; the excursions are 0.2 st and 0.05 st. They do not discriminate.

**Direction:** the flag moves the native render closer to the oracle on 9 of 9 resolved layers (the 0.02 to 0.07 st gaps on the five floor layers are estimator noise); none got worse. The three audible layers go from 4.29 st mean error to 0.08 st. The only layer that would get worse is Lyle Lead J3 B, which the oracle cannot judge.

## 4. Recommendation

**Flip: yes for the pitch law, with one open item, if the owner accepts oracle evidence without a hardware clip.** Number: mean pitch error on the three audible layers 4.286 st (default) to 0.079 st (flag), Wooden Queen alone 10.87 to 0.10 st, no resolved layer worse. The flag is already VERIFIED end to end for dispatch, DSP word, pitch law, key velocity and layers A / B / C (D311); this ablation adds the played-note comparison and shows no regression.

Why not unconditional:

- The reach is 3 programs of 384 (Wooden Queen, Cinema Rise, Lyle Lead J3), all in banks C to F; 6 of 9 programs have an amount below 10 steps and do not move.
- The audit rule of 2026-11-17 ("every hardware clip at or below its old score") cannot be applied: no clip contains these programs, and no full LLE audio exists for synth layers.
- Lyle Lead J3 B (native +1.74 st when the flag is on) is unverified: the layer is silent in the oracle record.
- A flip changes `render_hash` goldens (`engine` / `synth` segments only if a golden program uses these amounts; unchecked here) and needs `--legacy-synth-osc-env-morph` or equivalent to opt out, as for D223.

## 5. Implications

- The default linear +/-12 st path is wrong by 10.9 st on Wooden Queen; the flag removes that. Nothing in this file contradicts D217 / D222 / D311.
- The audible A/B of the 3 programs that move (D223 follow-up) stays the owner's call; this file gives the oracle half of it.

## 6. Follow-ups

- Decode layer enable (Lyle Lead J3 B, Bounce Clav B) to settle the one open layer.
- Full-LLE audio of a synth layer (not available) would give a level and spectrum comparison; until then this is a pitch ablation only.
- **Done (D322, 2026-12-18):** the owner flipped on oracle evidence; 9 of 384 programs change and the golden is unchanged. Original list: add the `--legacy-` opt-out, update `docs/ROADMAP.md` line 135, `default-flip-audit.md` row, `synth-engine.md` s313, regenerate the golden `render_hash`, and re-run `program_sweep` over the 384 programs.
