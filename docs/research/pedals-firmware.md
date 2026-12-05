# Pedals in the firmware: CC map, value law, sostenuto, soft pedal

- **Checked:** 2026-12-05
- **Sources (local, never committed):** OS v1.66 ARM image (`target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`), the ARM harness (`tools/arm_keydown.py` rig, `tools/arm_piano_load.py` library stub, settled snapshot), the factory `.npno` `Velvet Grand Med 6.1.npno` of `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; earlier notes [piano-pedal-keyup](piano-pedal-keyup.md) (D262, D263), [keybed-link](keybed-link.md), [synth-sustped](synth-sustped.md), [piano-extra-voices](piano-extra-voices.md). Derived numbers only; no firmware bytes are quoted.
- **Question:** (OQ20 residual, OQ52, beans `ns4-pdky`, `ns4-llac`) Which MIDI controllers does the firmware read as pedals, which values does it act on, and what do sostenuto and the soft pedal do to the piano voices on the real ARM + SMP path? Is the pedal-lift key-up observable now? What do the native engine and the LLE input do with the same events?

Tags follow `.agents/rules/provenance-in-code.md`. Every VERIFIED row names the command; harness limits are listed in section 6 instead of being guessed around.

## 1. Result

| Item | Firmware (ARM harness, OS v1.66) | Native engine / LLE | Verdict |
|---|---|---|---|
| MIDI controller to pedal map | The controller dispatch `0xC0085780` compares CC 64 / 66 / 67 / 114 and posts one pedal event class with subtype 0 / 1 / 2 / 3; CC 123 (all notes off), CC 0 / 32 (bank) and every other CC take other paths (s2) | `input.rs` sends CC 64 / 66 / 67 / 11 | CC 64, 66, 67 **VERIFIED**. CC 11 reaches 12 to 15 DSP words, not a pedal subtype (s2). CC 114 is a fourth firmware pedal-class CC with no engine or LLE counterpart (open) |
| Sustain CC64 value law | The pedal state changes only for the exact values 0 (up), 64 (half) and 127 (full); 1 to 63 and 65 to 126 change nothing, from up and from down (s3) | engine: `>= 64` is down, 26 to 63 half (`HALF_PEDAL_MIN`, ASSUMED) | **differs** (VERIFIED run). Earlier "65 to 126 act as pedal up" is corrected to "ignored" (s3) |
| Sostenuto CC66 | Binary: 64 and above down, 63 and below up. Holds only notes already down at the press (hold word on their voices, no key-up); a note struck after the press and a press before any note do nothing. Lift writes the same stage-1 damp as the sustain lift (s4) | `set_sostenuto_pedal` captures the active voices at the press | **matches** (VERIFIED run) |
| Soft CC67 | Binary, same threshold. Acts at the note-on only: a note struck after the press starts at a lower level (19 to 43 steps of 1/60 octave, 1.9 to 4.3 dB) and a faster rate word (the plain rate word of a velocity 15 lower); a held note is not changed; a note struck after the lift is plain (s5) | `soft_pedal_down`: amplitude x 0.76 (-2.4 dB) of new voices, flat; `damper_half` untouched | direction **matches**; size (firmware mean -3.3 dB, range -1.9 to -4.3) and velocity dependence **differ** (VERIFIED run, engine ASSUMED) |
| Control pedal CC11 | 15 DSP words per change (value 100 gives the float `0x3F480000` = 100 / 128), no piano voice write | `Pedal::Control` as CC 11 | matches the keybed-link s4 observation; the jack path is not observable |
| Pedal jack, Foot Switch A / B, triple pedal | Not observable: the harness has no pedal board (s7) | host inputs only | open |
| Pedal-lift key-up, release after a lift | Not observable: the harness runs only stage 1 of a lift and accepts no note-on after a completed key-up (s6) | unchanged | open |
| Organ and synth sustain | Not observed: needs a recalled program with an organ or synth layer (s7) | unchanged | open |

## 2. The firmware MIDI controller dispatch

Static read of the ARM image with `capstone`, checked by the run in s4. The function at `0xC0085780` (reached from the MIDI parser in every controller run below; arguments channel `r1`, controller `r2`, value `r3`) has this shape:

| Controller | Branch | Event posted |
|---|---|---|
| 64 (`0x40`) | `r2 = 0`, `bl 0xC00856A8` | pedal event class `0xC0576030`, subtype 0 |
| 66 (`0x42`) | `r2 = 1`, same call | subtype 1 |
| 67 (`0x43`) | `r2 = 2`, same call | subtype 2 |
| 114 (`0x72`) | `r2 = 3`, same call | subtype 3 |
| 123 (`0x7B`) | own branch | class `0xC057602C` (all notes off) |
| 0, 32 | own branch | bank select |
| all others | generic branch | class `0xC0576014` |

`0xC00856A8` writes one record of five words (class, port, channel, subtype, value) into two ring queues. The class word `0xC0576030` is also referenced from two other sites (`0xC008E00C`, `0xC019D444`); the consumer that maps the subtypes to the keyboard signal names was not traced. The firmware names the pedal signal group `Kbd Pedal` with `Kbd_Sustain`, `Kbd_Sostenuto`, `Kbd_Gate`, `Kbd_Hold`, `Kbd_Soft` (string table at `0xC01A49C8`, VERIFIED strings, no layout meaning beyond the names). Whether subtype 3 (CC 114) is Gate, Hold or a rotor pedal is open.

Run: 60 ticks after each controller with the piano bound and no note (`bind`, library stub, as in s4): total ARM messages for value 127 / 0: CC 64 3 / 0, CC 66 0 / 0, CC 67 0 / 3, CC 11 12 / 12, CC 4 12 / 12, CC 7 378 / 4, CC 1 0 / 0, CC 65 3 / 0, CC 68 6 / 3, CC 69 0 / 9, CC 10 7 / 14, a neutral CC 3 0 / 0. Block coverage of CC 64, 66 and 67 contains blocks of `0xC00856A8..0xC008577C` and `0xC00859E0..0xC0085A00` that CC 3 does not. CC 66 and 67 write no DSP word (the effect is in the ARM voice start, s4 and s5); CC 11 writes DSP words only (`0x193200` and the float `0x3F480000` for value 100, `0x3200` and 0 for value 0).

VERIFIED: the controller to subtype map for 64, 66, 67 (static read plus the effects in s3 to s5). ASSUMED: nothing else in this table. The coverage experiment is not a committed tool (it was a scratch script); the behaviour rows in s3 to s5 are what `tools/arm_pedal_probe.py` reproduces.

## 3. CC64 value law (sustain, half, full)

`tools/arm_pedal_probe.py --preset sustain-law:N` for N in 1, 40, 63, 64, 65, 100, 126, 127: note 60 at velocity 90, then CC64 = N (from up), CC64 = 127, CC64 = N (from down), CC64 = 0. The pedal state shows as the crossfade ramp writes `F3` on the two note voices (full: 0.141686 on record 81 and 0.159773 on record 80; half: 0.25 and 0.0238419; up: 0.25 and 0).

| N | from up | 127 | N from down | 0 |
|---|---|---|---|---|
| 1, 40, 63, 65, 100, 126 | no write | full ramps | **no write** (stays full) | ramps back to up |
| 64 | half ramps | full ramps | half ramps (leaves full) | ramps back to up |
| 127 | full ramps | no write (already full) | no write | ramps back to up |

So the firmware accepts exactly three controller values for CC 64. A pedal jack reads a three-position pedal or an ADC; how a jack reading becomes these values is not observable (s7). Consequence for the LLE: the live mapping `Pedal::Sustain` must send 0, 64 or 127; a continuous depth (for example 100) is silently ignored by the real firmware. `input.rs` passes values through unchanged (unit test `pedals_are_the_firmware_controller_numbers_and_values_pass_unchanged`); the reduction to {0, 64, 127} belongs to the live wiring (`ns4-lle6`), with thresholds ASSUMED until a jack measurement exists.

The half pedal changes how the note-off acts, not only the ramp: a note struck at CC64 = 64 releases at the note-off with `F16 = 0.999958` and `0.999814` (tau 1,104 ms and 247 ms) and no hold word ([piano-pedal-keyup](piano-pedal-keyup.md) s3 "half"); full pedal holds (`F16 = 1.0`).

Engine: `Stage4Engine` treats CC64 `>= 64` as down (so 64 is a full pedal) and the depth 0.2 to 0.5 as `damper_half`. The firmware treats 64 as the half position and 127 as full. Not changed (defaults, D22).

## 4. Sostenuto (CC66)

`tools/arm_pedal_probe.py --preset sostenuto:CC:before|after|two`, note 60 (and 64) at velocity 90, record writes of the SMP voice records:

| Script | Firmware | Engine |
|---|---|---|
| press, then note-on, note-off | note-off is the plain sequence (stage 1 at +3 / +4 ticks, stage 2 at +52 ticks: release `F16 = 0.998954`, key-up start on record 97) | `sostenuto_held` is set only for voices active at the press: same |
| note-on, press, note-off | hold word `F16 = 1.0` on records 80 and 81 at the note-off; no key-up | held voice: same |
| lift of the held note | one damp record (`F16 = 0.979331`, tau 2.2 ms, record 93); no stage 2 in 1,500 ticks (limit, s6) | releases with its own rule at the lift |
| A down, press, B struck, A off, B off | A: hold word. B: plain release at its note-off (`F16 = 0.998826`, tau 39.2 ms, key-up start on record 107) | A held, B not: same |
| value 1, 63 | plain note-off (no hold) | |
| value 64, 100 | hold word | |

Threshold: 64 and above is down, 63 and below is up (VERIFIED run, `sost_cc*` runs: 1, 63 up; 64, 100 down). Pedal-lift key-up is not observable (s6).

## 5. Soft pedal (CC67)

`tools/arm_pedal_probe.py --preset soft:V:NOTE` against `plain:V:NOTE`, note 60 unless stated (voice start words of the first and second note voice):

| Velocity | Level plain (v1 / v2) | Level soft (v1 / v2) | Steps of 1/60 octave (v1 / v2) | Rate word plain (v1 / v2) | Rate word soft (v1 / v2) |
|---|---|---|---|---|---|
| 1 | 0.0248 / 0.0229 | 0.0156 / 0.0144 | 40 / 40 | 370 / 374 | 370 / 374 |
| 30 | 0.0864 / 0.0797 | 0.0544 / 0.0502 | 40 / 40 | 370 / 374 | 370 / 374 |
| 45 | 0.1387 / 0.1387 | 0.0947 / 0.0874 | 33 / 40 | 336 / 360 | 370 / 374 |
| 60 | 0.2007 / 0.2007 | 0.1419 / 0.1419 | 30 / 30 | 336 / 314 | 336 / 360 |
| 75 | 0.2471 / 0.2443 | 0.1961 / 0.1961 | 20 / 19 | 270 / 234 | 336 / 314 |
| 90 | 0.3789 / 0.3833 | 0.2360 / 0.2333 | 41 / 43 | 270 / 226 | 270 / 234 |
| 105 | 0.5058 / 0.5000 | 0.3536 / 0.3577 | 31 / 29 | 236 / 190 | 270 / 226 |
| 120 | 0.6674 / 0.6447 | 0.4612 / 0.4559 | 32 / 30 | 202 / 154 | 236 / 190 |
| 127 | 0.6830 / 0.6598 | 0.4719 / 0.4665 | 32 / 30 | 202 / 154 | 236 / 190 |
| 90, note 84 | 0.3415 / 0.3415 | 0.2443 / 0.2443 | 29 / 29 | 462 / 404 | 540 / 488 |

(Level `F15` of the voice block, rate word `F17` as the decay count `d` of the hold decay `1 - d / 2^24`; steps = `round(-60 log2(soft / plain))`, `level_steps` in the tool.)

- The rate word of a soft note equals the plain rate word of a velocity 15 lower for every sampled velocity from 45 to 120 (soft 60 = plain 45, 75 = 60, 90 = 75, 105 = 90, 120 = 105; soft 45 = plain 30 = the floor at 1 and 30). VERIFIED (run).
- The level is lower by 19 to 43 steps (1.9 to 4.3 dB, mean 32.9 steps = 3.3 dB over the 20 voice values of the table), not a constant: it is neither the plain level of velocity - 15 nor a fixed step count. No closed form is claimed.
- The press acts at the note-on only: a note struck first and the pedal pressed afterwards starts and ends like a plain note (no write at the press, plain key-up at the note-off); a press followed by a lift before the note leaves the note plain; value 1 and 63 are plain, 64 and 100 soft (VERIFIED run).
- The note-off of a soft note is the plain sequence (no hold).
- Engine: `soft_pedal_down` multiplies the amplitude of new voices by 0.76 (-2.4 dB), the same for every velocity, and leaves the decay alone. The direction matches; against the engine's -2.4 dB the firmware is between 0.5 dB higher (note 60 velocity 75) and 1.9 dB lower (velocity 90), 0.9 dB lower on average over the 20 values, and it also uses the faster decay of the lower velocity. Not changed (a firmware soft-pedal path would be a new opt-in, follow-up).

## 6. Why the pedal-lift key-up was not observable (bean `ns4-pdky`; resolved, see the end of this section)

Diagnosis of the harness limit named in [piano-pedal-keyup](piano-pedal-keyup.md) s4, run with block-coverage hooks on the same rig (scratch scripts, not committed):

1. After a completed plain key-up the note-on bytes of the second note enter the UART2 software ring (head advances 6 to 9 to 15 to 21) but the consumer never runs: the tail stays at 6 for 20,000 idle ticks (0.83 s). It is not a time-out: a second note-on after 5,000, 10,000 and 20,000 idle ticks (each followed by a note-off) starts no voice and leaves the tail at 6. So the MIDI consumer path (parser `0xC008D468`, note post `0xC0085630`) is blocked, not late. The idle tick executes about 12 basic blocks, all in the scheduler idle loop (`0xC024B104`, `0xC0062F0C`) and the queue dispatch (`0xC00A0254..0xC00A0480`), so no task is spinning.
2. During the note-off itself 2.9 million basic blocks run in the 2,000-tick window, almost all in a 64-bit timer wait inside `0xC00AD4DC` (the stage-1 writer): the loop at `0xC00AD56C` waits until a 64-bit counter passes `now + delta` with `delta` at most 0x30 counter units (read from the listing, the loop's exit follows the emulated timer). The counter advances with the emulated timer, so each wait costs instruction budget but ends; it is not the block.
3. The queue objects the dispatch visited after the note-off (`0x90015210`, `0x900292B0` and a null entry) have head equal to tail, so the block is not a pending message in those queues (a scan of the dispatch sites `0xC00A0268`, `0xC00A0444`, `0xC00A0470` only). The task that waits is not identified. Candidates: a wait on a DSP / SMP acknowledge that the harness never delivers (the stage-2 key-up start is queued from a timer job, `0xC003EDE8`, not decoded), or a semaphore released by an SMP interrupt.
4. A pedal lift runs stage 1 only (record 93 damp, tau 2.2 ms): no 44 ms release and no key-up start follow, for sustain and for sostenuto, in 1,500 ticks.

**Resolved 2026-12-05** ([piano-pedal-keyup](piano-pedal-keyup.md) s3b): the guard byte `0x8000C004` of the deferred-event pump stays set because the wait of `0xC00AD4DC` cannot finish inside the harness's call to the timer handler; with the counter advanced at `0xC00AD56C` (`arm_piano_keyup.py --skip-spin`) the consumer runs and the pedal-lift key-up is observed. The points 1 to 4 above stay as measured.

## 7. What the harness cannot observe

- **Pedal jack, Foot Switch A / B (`Edt_Sys_kPedalFootSwitch1Func`, `...Switch2Func`), triple pedal, rotor pedal, control pedal A/D:** the harness has no pedal board or ADC; the jack signals never enter the ARM. Only the MIDI path (s2) is run. The names `Edt_Sys_kPedalSustainType`, `...SustainFuncR`, `...RotorType`, `...RotorFunc`, `...FootSwitchType`, `...FootSwitch1Func`, `...FootSwitch2Func` exist as strings (VERIFIED) but their readers were not traced.
- **Organ and synth sustain:** the settled state binds only the piano (`synth_voice_event` and the organ key path never fire), so CC64 has no organ or synth voice to hold ([synth-sustped](synth-sustped.md) s3). A recalled program (`tools/arm_program_load.py` EEPROM image, full-machine boot) with an organ or a synth layer is needed; not run here.
- **Half pedal on the real jack:** the three values of s3 are what MIDI can express; what the jack ADC maps to is not observable.

## 8. LLE golden harness

`lle_golden --sustain` (opt-in, `Scenario::with_sustain`, `crates/nord-lle/src/golden/`) adds CC 64 = 127 at `ticks / 16` and CC 64 = 0 at `3 * ticks / 4` to a scenario that has notes. No pinned scenario sets it, so the default pins and fingerprints are unchanged (unit test `the_sustain_script_is_opt_in_and_brackets_the_notes`, `sustain_is_an_opt_in_flag_that_reaches_the_event_script`). A `--check` or `--write` with `--sustain` compares against pins made without it and reports a mismatch (like `--notes`); use it with `--matrix` or a separate `--pins` file. It is a way to run the real ARM + SMP path with the pedal; it asserts nothing about the audio.

## Implications

- The LLE input mapping CC 64 / 66 / 67 is verified; CC 11 is the control-pedal DSP words (keybed-link s4). `ns4-llac` second item is settled for the MIDI path; the jack path stays open.
- The LLE live wiring must quantise the sustain depth to 0, 64 or 127 (the firmware ignores everything else). The native engine's `>= 64` rule treats the half position as a full pedal; the firmware has 64 as half. Flipped by D279 (the native engine now follows the firmware).
- Sostenuto matches the engine; no change.
- The soft pedal differs in size (-0.5 to +1.9 dB against the engine, mean +0.9 dB) and in the decay word; D279 makes the firmware law the default (opt-out `--legacy-piano-soft-pedal`), the residual is measured at note 60 only.
- OQ20 narrows to the pedal-lift key-up and release only; the half-pedal law is answered for the MIDI path.

## Follow-ups

1. Identify the task that never wakes after a completed key-up (s6): find the waiter on the semaphore or acknowledge the stage-2 job `0xC003EDE8` needs, answer it in the harness, then rerun `piano-pedal-keyup` cases (a) and (b).
2. Decode the consumers of the pedal event class `0xC0576030` (subtype to `Kbd_*` signal) and the CC 114 subtype; read the readers of `Edt_Sys_kPedal*` for the jack path.
3. Organ and synth sustain on a recalled program (`arm_program_load.py`), five exception programs of [synth-sustped](synth-sustped.md).
4. A hardware clip of soft-pedal notes at known velocities for a firmware soft-pedal opt-in; the level law of s5 has no closed form yet.
5. LLE live wiring (`ns4-lle6`): quantise the pedal depth to 0 / 64 / 127.
