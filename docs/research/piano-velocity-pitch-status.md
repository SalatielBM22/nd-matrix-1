# Piano velocity law and pitch law: what is traced and what is wired

- **Checked:** 2026-12-05 (branch from `origin/main` at `f5d8c6555`).
- **Sources:** [piano-sound-load](piano-sound-load.md) sections 6 to 11, [piano-touch-curves](piano-touch-curves.md), [piano-dsp-path](piano-dsp-path.md) sections 1 and 7, `crates/nord-core/src/piano/{velocity_curve,velocity_level,npno_level,level_q23,step_q32,touch_curve,extra_voice}.rs`.
- **Question:** two ROADMAP 7b.5 items read "Piano velocity law: the call-frame word `X` of the level procedure is not traced (needs the key-down capture)" and "Wire the pitch (cents) and level (60 steps per octave) laws into `PianoLayer`". Are they still open?

## Answer

| Item | State | Evidence |
|---|---|---|
| Call-frame word `X` | **Traced, no key-down capture needed.** `X = clamp((128 - 0x13) * T >> 7, 0, 249)`, `T = curve[curveId][r8]` (byte table `0xC0532664 + (curveId << 10)`), `r8` = internal velocity from the 8-curve table at `0xC02B3128`; 79 of 79 swept `X` values exact. The note-on came from the real firmware MIDI path (UART2 into `0xC00BC8AC`), not from a hand call | piano-sound-load s6 to s8 |
| Velocity to level law | `n = rec[0x5E] + 2 X + 60 - b1 - b2 - b3`, `amp = level_q23(n)`; full chain from the `.npno` file, 96 of 96 random notes, gain word 12 of 12 | piano-sound-load s9 to s11 |
| Touch curves (`curveId` 10 / 11 / 13) | Firmware tables, 27 of 27 against the ARM, 384 of 384 factory programs, default since D165 | piano-touch-curves |
| Level law in `PianoLayer` | **Wired and default** for `.npno` sounds (`firmware_velocity_level`, D23, `piano/extra_voice.rs`); `VelocityTouch` power laws remain only for sounds without a level model (SFZ / WAV / synthetic) | `render-patch --legacy-piano-level` |
| Pitch law in `PianoLayer` | **Not wired, and not needed**: see below | `step_q32.rs` test |

## Pitch law

The engine step is `2^(semitones / 12)` in `f32` (`extra_voice.rs`), the ARM's is the 1,201-entry Q24 table at whole cents. Test `engine_ratio_equals_the_firmware_step_within_two_millicents` compares both at every whole cent from 0 to -4800: **maximum 0.0015 cent** (EMPIRICAL measurement, deterministic test). The remaining differences are the ARM's whole-cent rounding of the per-key tuning term (`tuning_cents` stays fractional in the engine, at most 0.5 cent, far below the roughly 5 cent audibility threshold) and the unity clamp. Replacing the closed form with the table would change no note audibly and costs a lookup per voice start, so `step_q32` stays a verified reference helper and is not wired.

What is genuinely not matched is the step cap: the ARM only produces steps `<= 1` (the SMP decodes one sample per frame, ROADMAP "Edge handling ... step limit"), which is a stroke-selection property already carried by the firmware record choice.

## Not done

- No new ARM run: the earlier runs already cover the velocity sweep (Clavinet every odd velocity, two further sounds every 4th) over the real MIDI input path. A capture of the PNO core 1 voice words (round 29 of [lle-fx-stage-install](lle-fx-stage-install.md)) would be a second, independent check of the same words. Not run here, so no new max-error-in-dB figure exists: the recorded error of the level chain is 0 (exact integer equality).
- The default of `firmware_velocity_level` and the Touch curves is unchanged; no flip is requested.

## Implications

Both ROADMAP items were stale; the velocity item is checked, the wiring item is closed by measurement instead of code.

## Follow-ups

1. Optional: PNO core 1 key-down capture as an independent check of `amplitude_q23` words.
2. Layer-2 strokes and the per-key byte sums for keys other than the swept ones (piano-sound-load follow-up 2).
