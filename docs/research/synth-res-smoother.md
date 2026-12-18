# Synth resonance pass smoother: oracle step traces and native port

Checked: 2026-12-17 (MAC decoded: [synth-res-mac](synth-res-mac.md); the word is strip word 9, not 10)
Sources: ORG core 2 LLE (`sharc-org`, image `dsp_image_2_ORG.bin` of OS v1.66, loaded with `tools/ns4_dsp_ldr.py`), [synth-filter-links](synth-filter-links.md) s2, [synth-stage-equations](synth-stage-equations.md) s4, [synth-resonance-law](synth-resonance-law.md) s5, D214, D223.
Question: `--synth-fw-resonance` ports the settled table position (D214) but not the firmware smoother `w10 <- 0.995 w10 + 0.005 w`. Does the firmware move the position gradually on a knob change during a note, and does a native stage with the smoother equal the firmware transient?

## 1. Result

| # | Finding | Tag |
|---|---|---|
| 1 | The firmware has the smoother. Strip word 9 moves toward the common word 7 (`knob / 127 - 0.5`) once per pass; `W28 = DM(0xC2926)` is the table position `64 + 128 w9` | VERIFIED (run) |
| 2 | Knob step traces (resonance 20 to 110, 110 to 20, 64 to 127; step before pass 100; 600 passes each; sounding voice, note 60) equal the native smoother bit for bit, strip word 9 and `W28` (0 of 1800 passes differ) | VERIFIED (`tools/synth_filter_links.py res-step`, test `native_smoother_equals_the_oracle_step_traces`) |
| 3 | Rounding: 40-bit registers (32-bit significand, nearest even) between the multiply, multiply and add, truncating store to the 32-bit word; `W28 = round_half_even(rn32(w9 + 0.5) 2^31)`. Decoded from the listing in [synth-res-mac](synth-res-mac.md) | VERIFIED (listing and run, max err 0; test `plain_float_rounding_misses_half_of_the_oracle_words`) |
| 4 | Time constant: `0.995` per pass, 200 passes, about 19 ms at the SY frame rate (pass = 2 frames, `STRIP_PASS_FRAMES`) | VERIFIED (pole), ASSUMED (pass period on the ear) |
| 5 | Native: `ResonanceSmoother` (`synth/fw_res_smoother.rs`) behind `SynthLayer::fw_res_smooth` / `--synth-res-smooth`, default off; steps once per `period_frames` engine frames while the layer runs, idle included | native |

## 2. Method

```
cargo build --release -p nord-sharc
uv run python tools/ns4_dsp_ldr.py target/DSP/dsp_image_2_ORG.bin --sram DIR
NS4_SHARC_ORG=target/release/sharc-org NS4_ORG_IMAGE=DIR/core2_sram.bin \
    uv run python tools/synth_filter_links.py res-step --csv docs/research/data/synth-res-step.csv
```

The script writes the resonance word before pass 0 and again before pass 100 (`--msg`), runs 600 passes and reads `W28` after each pass ([data/synth-res-step.csv](data/synth-res-step.csv): `oracle_word`, `oracle_pos`, `model_pos`). `oracle_pos = (word >> 24) + (word & 0xFFFFFF) / 2^24`. The Rust test replays the three cases pass by pass (one native pass per frame) against `oracle_pos`.

## 3. Decisions of the port

- The firmware keeps `w10` per strip; every strip sees the same target, so one state per layer is equal. It runs every pass, also with no note, so the native state advances while the layer is idle.
- Start state: the oracle starts at `w10 = 0` (boot). The native layer snaps to the target on its first frame (a layer idle for seconds has settled); `ResonanceSmoother::centred()` is the boot state used by the golden test. Hardware glides from the previous program's value across a program change; the native layer keeps its own state and does not reset it on `apply_program`.
- Position map unchanged: the settled value is `resonance_position` (D214), so the flag only adds the glide.

## Implications

- A resonance knob move during a note gets the firmware's 19 ms glide behind a flag. It is below the audible threshold on slow moves; it matters for fast sweeps (a step in the damping) and for audio-rate automation.
- No default changes. `--synth-res-smooth` stays opt-in: the transient is not covered by any of the 17 clips and the project oracle is the firmware, so the evidence is the trace equality, not a score.

## Follow-ups

- ~~Decode the multiply-accumulate rounding~~ done 2026-12-17: [synth-res-mac](synth-res-mac.md).
- Confirm the pass = 2 frames period on the stage output (corner sweep at fixed `R`).
- Default decision after a listening A/B of fast resonance sweeps (owner).
