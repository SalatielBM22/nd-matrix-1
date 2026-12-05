# Piano key-up and release placement under the sustain pedal

- **Checked:** 2026-11-28
- **Sources (local, never committed):** the ARM harness (`tools/arm_piano_load.py` library stub, `tools/arm_keydown.py` rig, OS v1.66 image, settled snapshot), the factory `.npno` `Velvet Grand Med 6.1.npno` of `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; earlier work [piano-extra-voices](piano-extra-voices.md) s2 and s8 (D123, D262), [smp-slew](smp-slew.md) s6 (D68, D103), [piano-release-voice](piano-release-voice.md) (D226). Derived numbers only.
- **Question:** (OQ20 residual) When and with which gain, rate and decay does the firmware place the key-up record (stroke kind 2) and release the voices when the key goes up before the pedal lifts, after it, on a re-strike under the pedal, and at a half pedal? Does the engine rule (key-up sample and release at note-off, or at the pedal lift for pedal-held voices) match?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Result

| Case | Firmware (ARM harness, message level) | Engine | Verdict |
|---|---|---|---|
| plain: key-up, no pedal | at +3 / +4 ticks fast-damp writes to two pool records; at **+52 ticks (2.2 ms)** the release write `F16 = 0x3F7FBB6E` (44 ms) on both note voices and the key-up voice start with `F15 = 0x3F7FFFFE`, `F17 = 0x3F7FF38E` (0.2426 s), ramp 0.25 (velocity 90) | release and key-up sample at the note-off | **matches** within 2.2 ms (VERIFIED, s2) |
| (c) pedal lifted while the key is down, key-up afterwards | the lift writes only crossfade ramps; the key-up afterwards is the plain sequence above, same ticks, same words | note-off after the lift is a plain note-off | **matches** (VERIFIED, s2) |
| (a) key-up before the pedal lift | **2026-12-05 (s3b): the lift writes the fast-damp record, the 44 ms release on both voices and one key-up start (record 106, `F15 = 1.0`), same words as the plain key-up; matches the engine's rule.** First run: the note-off writes the **hold** word (`F14 = 1.0, F12 = F11 = 0, F16 = 1.0`) to both note voices and starts no key-up. The lift writes one fast-damp record. Neither the 44 ms release nor a key-up start appeared in 12,000 ticks (0.5 s) | voices held at the note-off, released with one key-up at the lift | hold at the note-off **matches**; the placement at the lift is **not observable** in this harness (s4) |
| (b) lift with the key already up | **s3b: the same stage 2 as (a), 3,400 ticks after the key-up** | same | **matches** (VERIFIED, s3b) |
| (d) re-strike under the pedal | the second note-on writes the hold word again to the first pair and starts a new pair; the old pair gets no damp | the engine damped the older instance with its soft release | **differs** (VERIFIED message; the lift releases both pairs and starts one key-up, s3b; default since D282, `--legacy-piano-pedal-restrike` damps) |
| (e) half pedal | CC64 = 64 only; 65 to 126 are **ignored** (no state change from up or from down, corrected 2026-12-05, [pedals-firmware](pedals-firmware.md) s3), 127 is the full pedal (s5). At 64 the note-on picks a different record for the first voice and the note-off writes `F16 = 0.999958` (1,104 ms) and `0.999814` (247 ms) to the two voices; no key-up start in 800 ticks | `damper_half` slows the release for CC64 values from 0.2 x 127 up | not comparable, not changed (s5) |

## 2. Method and reproduction

`tools/arm_piano_keyup.py` loads one factory `.npno` through the real firmware loader (library stub), binds it, plays note 60 through the UART2 model and records, per phase, the SMP voice record writes the ARM makes (`Message.path == 1`, record array `0x92848 + 54 k + f`): release writes (`F14, F12, F11, F16`; `F16 = 1.0` is the hold word, D68), voice starts (`F-18` plus the stroke words, with level `F15`, rate `F17` and ramp from the voice block `0x9251C` / `0x92528` the pointer word `block - 2` names), and ramp writes (`F3`). One timer tick is 41.67 us (24 kHz, D130, `tools/arm_steady.py`); the older `arm_piano_pedal.py` windows of 10 ticks (0.4 ms) show only the first stage of a note-off, which is why its note-off counts (8 / 4) never contained the key-up start.

```bash
uv run --with unicorn python tools/arm_piano_keyup.py target/fw_unpacked/bank0_CODE.bin \
    target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap \
    --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
    --npno "Piano/Grand/Velvet Grand Med 6.1.npno" --scenario plain --scenario a --scenario c --scenario d
# the 0.5 s window of case (a): add --scenario a --tail 12000
```

Unit tests: `tools/tests/test_arm_piano_keyup.py` (synthetic messages, no firmware).

## 3. Measured sequences (Velvet Grand Med 6.1, note 60, velocity 90, pedal CC64 = 127 unless noted)

Ticks are absolute within the scenario, us = tick x 41.67; `F16` tau is the per-update decay time constant at 21,701 updates per second (VERIFIED rate, smp-slew s6).

**plain** (`--scenario plain`)

| Tick | Event | Record | Words |
|---|---|---|---|
| 3 | note-on: two voice starts | 80, 81 | levels 0.3789 and 0.3833 (the two level calls), rate `d` 270 and 226 (hold decay `1 - d / 2^24`), ramp 0 and 0.25 |
| 203 / 204 | key-up, stage 1: release write | 93, 106 | `F16 = 0.979331` (tau 2.2 ms), pool records, not the note voices |
| 252 | key-up, stage 2: release write | 80, 81 | `F16 = 0.998954` (tau 44.0 ms) |
| 252 | key-up voice start | 97 | `F15 = 1.0` (`0x3F7FFFFE`), `F17` `d = 3186` (tau 0.2426 s), ramp 0.25 |

**a** (key-up under the pedal, then lift): note-on at the pedal-down starts the pair with the ramp on the **first** (damper-down stroke) voice, 0.25, and 0 on the second (plain: the reverse); note-off at tick 215: `F16 = 1.0` on records 80 and 81 (hold); pedal lift at tick 615: `F16 = 0.979331` on record 93 only. Nothing else in the tail (83 ms with the committed default, 0.5 s with `--tail 12000`).

**a2** (pedal pressed after the strike): the press writes ramps `F3` 0.1417 (record 81) and 0.1598 (record 80) (a crossfade of the two voices); the rest equals (a).

**c** (press, lift, then key-up): lift writes ramps back to 0.25 / 0; the key-up is the plain sequence.

**d** (re-strike): after the first note-off (hold on 80, 81), the second note-on at tick 415 writes the hold word to records 80 and 81 again, and starts records 93 and 94 (levels 0.2415, velocity 70, ramp 0.25 on the first). The second note-off holds 80, 81, 93, 94. The lift writes one fast-damp record (106). No record gets `F16 < 1.0` between the re-strike and the lift.

**half** (CC64 = 64): first voice level 0.3746 (the level call picks record 37 instead of 36) with ramp 0.0238; note-off writes `F16 = 0.999958` (tau 1,104 ms) to record 80 and `0.999814` (247 ms) to record 81; pedal lift: one fast-damp record.

VERIFIED (messages, reproducible command): every row. The tag does not extend to what the SMP does with the words beyond D68 (hold when `F16 = 1.0`).

## 3b. Run of 2026-12-05 with the key-up wait skipped (`--skip-spin`)

Cause of the harness limit (s4 below, resolved): the key-up writer `0xC00AD4DC` is entered from the deferred-event pump at the tail of the timer interrupt handler (`0x800007D8`, pump body `0x80000908`..`0x80000A30`, guard byte `0x8000C004` = 1 while it runs) and waits at `0xC00AD56C` for the 64-bit tick counter `DM 0x80001DC0` to pass `now + 48` units (48 ticks = 2.0 ms: the "+52 ticks" of the plain row). `arm_steady.inject_irq` runs the handler as a call, so no nested timer interrupt advances the counter; the pump is left with the guard set, the timer wheel `0x90032B80` (callbacks `0xC00BD33C`, `0xC023DFF4`, `0xC01E6368`, `0xC009B8B8`, the MIDI consumer among them) is stepped only through the second wheel while the guard is clear, and the UART ring tail never moves again (VERIFIED: with the counter advanced to its target at `0xC00AD56C` the guard clears and the tail follows the head, 9 / 9 after a second note-on). Not an SMP reply, not an event the firmware waits for.

`--skip-spin` (`install_spin_skip`) advances the counter at the wait, so the 48 ticks pass without ticks of emulation: event ticks of key-up writes read 48 lower than the real time (plain note-off at tick 203 instead of 252 with the same words); add 48 ticks (2.0 ms) to every key-up stage 2 below. Same note, same velocity (VERIFIED, `tools/arm_piano_keyup.py ... --scenario a --scenario b --scenario d --scenario half --scenario again --scenario again_pedal --skip-spin`):

| Scenario | Step | Writes |
|---|---|---|
| a | key-up under the pedal (+215) | hold word `F16 = 1.0` on records 80, 81; no key-up |
| a | lift (+615) | fast-damp `F16 = 0.979331` (record 93, 94, 95), then `F16 = 0.998954` (44.0 ms) on 80 and 81, **key-up start** record 106 (`F15 = 1.0`, `d = 3186`, ramp 0.25) |
| b | lift 3,400 ticks after the key-up | the same words as in (a): the lift places the key-up whenever it comes |
| d | re-strike under the pedal | hold on 80, 81 again, new pair 93, 94 (level 0.2415, velocity 70) |
| d | second key-up (+815) | hold on 80, 81, 93, 94 |
| d | lift (+1215) | fast-damp, `F16 = 0.998954` on **all four** records, **one** key-up start (record 110), not two |
| half (CC64 = 64) | key-up | `F16 = 0.999958` (1,104 ms) and `0.999814` (247 ms), no key-up; the lift then writes the plain stage 2: fast-damp, `0.998954` on 80 and 81 and the key-up start |
| again | second note-on 2,000 ticks after a key-up | starts a pair (levels 0.5548 / 0.5484 at velocity 70; the first note read 0.3789 / 0.3833 at 90) |
| again_pedal | second note-on after lift | the same; the pedal state is clear |

The level of the second note after a key-up (0.55 at velocity 70 against 0.24 for the re-strike at 70 and 0.38 at 90) is a state effect not yet explained (open; not the pedal: `again` has none).

## 4. Limits of the harness (resolved 2026-12-05, see s3b; kept for the first run)

1. After a completed key-up the firmware accepts **no further note-on** in this harness: `--scenario again` (note-on, note-off, 2,000 ticks, second note-on at velocity 70) prints no `start` event for the second note in 1,500 ticks. The stage 2 handshake with the SMP is stubbed (`install_dsp_ready`); a record allocation reply is probably missing. Re-strikes can therefore be run only while the first note is pedal-held (case (d)).
2. After the pedal lift of (a) the same holds (`--scenario again_pedal`: no `start` for the second note in 1,500 ticks after the lift). The lift runs stage 1 (one fast-damp record instead of two) but stage 2 (the 44 ms release of the note voices and the key-up start, which the plain note-off queues from a timer-driven job) never ran (`--scenario a --tail 12000`: only the record 93 write at the lift, 0.5 s long). Either the firmware needs the SMP reply here too, or the lift of a pedal-held note queues it by a path the harness does not feed. This note does **not** claim the firmware releases the held voices without a key-up: a piano never sustains forever, so the missing stage is a harness gap until a run shows otherwise.
3. CC64 values 65 to 126 looked like pedal up in the harness (s5, `--scenario half --cc N`, started from the up state). **Corrected 2026-12-05** ([pedals-firmware](pedals-firmware.md) s3): the firmware acts only on the exact values 0, 64 and 127 and ignores every other value, from the up state and from the full-down state (CC64 = 100 with the pedal down keeps it down). The real hardware pedal reaches the same logic through the pedal jack, not MIDI; the jack mapping is not observable.

## 5. Half pedal and the CC64 map

Values 40, 63, 65, 90, 100 and 126 (`--scenario half --cc N --tail 100`): the plain (pedal up) sequence (note-off stage 2 at +52 ticks with `F16 = 0.998954` and the key-up start on record 97). Not run through the tool: 0 (the plain scenario) and 80 / 110 (exploratory runs of this session, same result). 64: half sequence above. 127: hold. Engine: `HALF_PEDAL_MIN = 0.2` (`engine/pedals.rs`) turns `damper_half` on for CC64 from 26 to 63 and the full pedal at 64 and above (`SUSTAIN_DOWN`). The firmware map (64 half, 127 full, the rest up) is what a pedal jack with three positions gives, not a continuous MIDI law; it is not changed here (no firmware map for the pedal jack in the repository).

## Implications

- Key-up placement without the pedal (plain, (c)): the firmware starts the key-up record 2.2 ms after the note-off, with `F15 = 0.9999` at velocity 90 and the 0.2426 s decay (D226 words). The engine starts it at the note-off: a 2.2 ms offset (106 samples at 48 kHz) against a 44 ms firmware release and an 80 ms engine release; no change (EMPIRICAL judgement, no clip resolves 2 ms).
- Note-off under the pedal (a): the hold word is what the engine does (sustained, no release, no key-up). Match.
- Re-strike under the pedal (d): the firmware keeps the older pair ringing. The engine's damping of the old instance is not firmware behaviour. D263 adds the opt-in `firmware_pedal_restrike` (flag `--firmware-piano-pedal-restrike`). The key-up count after a re-strike is the engine's rule (one per note, ASSUMED).
- The pedal-lift key-up is observed (s3b): same stage 2 as a plain key-up, one key-up start per lift for a re-struck note. The engine rule matches. The half pedal at the key-up writes the slow decay and no key-up; the lift then runs stage 2. D282 flips the re-strike hold to the default. Still open: the 44 ms firmware release against the engine's own release, a single-note hardware recording, and the level of the note after a key-up.

## Follow-ups

- Single-note hardware recording of a note-off under the pedal, to check the 44 ms release and the key-up level against `F15`.
- The level state of the second note after a key-up (0.55 at velocity 70, s3b): find which state word carries it.
- The half pedal at the lift: the engine's `damper_half` slow release against the firmware stage 2 after a half-pedal key-up (s3b `half`): the firmware replaces the slow decay with the 44 ms release at the lift; not modelled (not changed here).
- Organ and synth sustain on a recalled program; the pedal jack path ([pedals-firmware](pedals-firmware.md) s7).
