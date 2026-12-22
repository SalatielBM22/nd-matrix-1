# Morph census over the factory programs

**Checked:** 2026-12-22.

**Sources:** OS 1.66 ARM image run under Unicorn (`tools/arm_morph_census.py`, `tools/arm_morph_fraction.py`), the factory backup RevK v1.66 (384 programs), the native engine (`morph_engine_census` of `nord-tools`, `tools/arm_morph_compare.py`), `docs/research/arm-edit-params.csv`. Only derived numbers are kept (D20, D128).

**Question:** which parameters do the factory programs morph on Mod Wheel, Aftertouch and Control Pedal, how does the firmware treat the fraction of a morphed value, and what does the native core ignore today? (`audio-remaining.md` row 22.)

## 1. Method

| Step | What it reads |
|---|---|
| Census | each `.ns4p` is stored in the EEPROM image and recalled; the value cells `[base, wheel, aftertouch, pedal]` of all 39 morph-capable ids in every edit store (layer stores, FX chains, common store), and the ids the firmware dispatches when one controller goes to 127 |
| Engine | the depths `Stage4Engine::apply_program` holds, named by firmware id |
| Compare | cell against engine instance, within one step |
| Fraction | one program per parameter and source: the words of a morphed Q16.16 value against the words of the whole steps next to it |

```bash
uv run --with unicorn python tools/arm_morph_census.py run target/fw_unpacked/bank0_CODE.bin \
    target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
    --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
    --out target/morph_census.jsonl --jobs 4
```

```bash
cargo run --release -p nord-tools --bin morph_engine_census -- ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" > target/morph_engine.csv
```

```bash
python tools/arm_morph_compare.py target/morph_census.jsonl target/morph_engine.csv
```

Store map used by the compare: `fx0..fx2` = synth chains, `fx3` = organ chain (both organ layers), `fx4`, `fx5` = piano chains (EMPIRICAL: the depths of all programs line up, s3). `fx6..fx11` and the `ext` stores are second copies and are not counted.

## 2. Law (already ported)

`x = base + dW w(vW) + dA w(vA) + dP w(vP)`, `w = v / 128` and `1.0` at 127, clamp on the total, delivered as Q16.16 ([morph-fw-vs-native](morph-fw-vs-native.md) s2, D159, D166).

## 3. What the factory programs morph

127 of 384 programs have at least one depth the firmware loads (no errors). The counts are programs; one program can count under several sources. Mirror stores are left out.

| Parameter | Firmware id (`Edt_` omitted) | Programs | Wheel | A.T. | Pedal | Engine: same | Engine: missing |
|---|---|---:|---:|---:|---:|---:|---:|
| Filter frequency | `Syn_kFltFreq` | 63 | 60 | 3 | 0 | 63 | 0 |
| Synth B level | `SynCom_kLayerLevelSynB` | 20 | 20 | 0 | 0 | 20 | 0 |
| Osc Ctrl | `Syn_kOscCtrl` | 19 | 18 | 1 | 0 | 19 | 0 |
| Filter env amount | `Syn_kFltEnvAmt` | 16 | 16 | 0 | 0 | 16 | 0 |
| Synth A level | `SynCom_kLayerLevelSynA` | 16 | 14 | 2 | 0 | 16 | 0 |
| Synth C level | `SynCom_kLayerLevelSynC` | 12 | 12 | 0 | 0 | 12 | 0 |
| Amp mid / filter frequency | `Effects_kAmpMidFreq` | 11 | 11 | 0 | 0 | 10 | 1 |
| Delay mix | `Effects_kDlyMix` | 9 | 9 | 0 | 0 | 6 | 3 |
| Osc env amount | `Syn_kOscEnvAmt` | 9 | 6 | 3 | 0 | 9 | 0 |
| Fx1 amount | `Effects_kFx1Amt` | 8 | 8 | 0 | 0 | 7 | 1 |
| Delay rate | `Effects_kDlyRateClkDiv` | 6 | 2 | 4 | 0 | 6 | 0 |
| Filter resonance | `Syn_kFltRes` | 6 | 6 | 0 | 0 | 6 | 0 |
| Amp drive | `Effects_kAmpDrive` | 5 | 4 | 1 | 0 | 5 | 0 |
| Fx2 rate | `Effects_kFx2Rate` | 5 | 5 | 0 | 0 | 5 | 0 |
| Piano A level | `PnoCom_kLayerLevelPnoA` | 5 | 5 | 0 | 0 | 5 | 0 |
| Piano B level | `PnoCom_kLayerLevelPnoB` | 5 | 5 | 0 | 0 | 5 | 0 |
| Reverb amount | `Effects_kRvbAmt` | 5 | 5 | 0 | 0 | 5 | 0 |
| Fx1 rate | `Effects_kFx1RateClkDiv` | 4 | 3 | 1 | 0 | 3 | 1 |
| Fx2 amount | `Effects_kFx2Amt` | 4 | 4 | 0 | 0 | 3 | 1 |
| LFO amount | `Syn_kLFOAmt` | 3 | 3 | 0 | 0 | 3 | 0 |
| LFO rate | `Syn_kLFORateClkDiv` | 2 | 1 | 2 | 0 | 2 | 0 |
| Arp range | `Syn_kArpRange` | 1 | 1 | 0 | 0 | 1 | 0 |
| Delay feedback | `Effects_kDlyFbkAmt` | 1 | 1 | 0 | 0 | 0 | 1 |

No factory program morphs the other 16 of the 39 morph-capable ids: the two organ layer levels, the 9 organ drawbars (`Org_Preset_kDb1` to `kDb9`), Leslie speed (`kEffectsLeslieSpeed` and the obsolete id), arp rate (`Syn_kArpRateClkDiv`) and `Ext_kCCValue1/2`. No factory program uses the Control Pedal source at all.

The engine holds no depth with a different value and none the firmware lacks. Every `missing` effect depth sits on a disabled unit (the engine drops it; the firmware still dispatches it): Chord N Melody (amp off), Frozen Time Whl (delay off on one of two chains), Horizon Whl, Distorted Whl II and Rudiments (delay off on the affected chains), Sine Rain Pad (Mod 1 off), Stereo AnaStr II (Mod 2 off). The arp range of FM Harpies was the one gap on an enabled layer; it is ported (s6).

## 4. Fraction of a morphed value

VERIFIED (ARM run). `continuous`: the words at a fraction differ from the words of every neighbouring whole step.

| Parameter | Firmware | Native |
|---|---|---|
| Layer levels, filter frequency / resonance / envelope amount, LFO amount / rate, Osc Ctrl, Osc Env Amount, Amp drive, Amp mid frequency, delay mix / feedback / rate, reverb amount, Fx1 amount, Fx2 amount | continuous | `f32`, except the 7 bit rounding of Fx1 / Fx2 amount and of the Amp mid frequency index (at most half a step, not ported) |
| Fx2 rate | program dependent: continuous (Roto EP Ondre J) or nearest step (B3 Old Forest) | nearest step (D163) |
| Fx1 rate | s5 | ignored by the firmware stages (s5) |
| Arp range | nearest step, half up (s6) | dropped at load (s6) |
| Layer level of a layer that sends nothing (Crackle n Pd, Affection, Ballad Layer, Strings Trem) | no words | not compared |

## 5. Fx1 rate (`kFx1RateClkDiv`)

**Gap.** The firmware Mod 1 stages (the default) read the stored 7 bit rate word. `apply_morph` moved only the Hz value of the engine models, so a Morph on the Fx1 rate did nothing on the default path. 4 factory programs have it: C and G, EP Chop Whl, Clean Marimba AT and Sine Rain Pad (its Mod 1 is off).

**Firmware law** (ARM run, each type set on chain `fx4`, rates 40.25, 64.75, 100.5 against the neighbouring steps):

| `kFx1Type` | Rate word at a fraction |
|---|---|
| 0 to 3 (A-PAN, TREM) | linear: `12800 + 16384 x` for types 2, 3 (exact integers) |
| 4, 5 (RM) | linear interpolation between the two table entries (65.5 on Clean Marimba: the mean of the words of 65 and 66) |
| 6 to 9 (A-WAH, WAH) | the word of the nearest step (`x.5` rounds up) |
| 10, 11 (PUMP, free running) | linear |

**Port.** Opt-in `FirmwareFx::mod1_rate_morph` (`--fx-mod1-rate-morph`), `fx/mod1_rate_morph.rs`: the Morph writes the step and fraction the firmware stages read. Off by default, so the default render does not change. Not covered: a PUMP synced to the Master Clock keeps the clock division of the loaded rate (no factory program morphs the rate of a PUMP).

**Effect** (`morph_engine_census --audible --fx-mod1-rate-morph`, one depth at a time, four notes): EP Chop Whl piano A and Clean Marimba AT piano A change (difference -15.3 dB and -3.1 dB against the controller at rest); without the flag they are bit identical. C and G stays identical with its rate depth alone because the same wheel raises the Fx1 amount from 0.

## 6. Arp range (`kArpRange`)

**Gap.** The decoder skipped the three depth words after the Range value, so the Morph was lost at load. 1 factory program has it (FM Harpies layer A, wheel +22 on 7).

**Firmware law** (ARM run: Range 7 on layer C, chord C E G held, a fraction dispatched before the keys):

| Value | Notes played | Law |
|---|---|---|
| 7.0, 7.25 | C4 E4 G4 | as 7 |
| 7.5, 7.75 | C4 E4 G4 C5 | as 8 |

The fraction rounds to the nearest step, half up.

```bash
uv run --with unicorn python tools/arm_arp_range.py run target/fw_unpacked/bank0_CODE.bin \
    target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin PROGRAM.ns4p \
    --raw 7 --morphed 7.5 --keys 60,64,67 --seconds 2 --tempo 120 --out target/arp_morph.json
```

`PROGRAM.ns4p` was `Horizon Whl` of the factory backup.

**Port.** `SynthLayerDecoded::arp_range_morph` (bits `+147..+171`) and `SynthMorphSet` slot 6, played only under the existing opt-in `--synth-arp-range-law` (D1083), in the walk modes (Up, Down, Up/Down), not in Gate mode. The morphed value goes to `SynthLayer::arp_range_morphed`, so the panel and a saved program keep the base.

**Effect on the factory bank: none.** FM Harpies plays its arpeggio with ZIG ZAG. ZIG ZAG, Random and Poly keep the engine walk (`firmware_walk_applies`), because the ARM walk was never captured for them, so its render is bit identical with and without the flag (`--audible`, 4 s). The port covers Up, Down and Up/Down programs.

## 7. What else the native core ignores

| Item | State |
|---|---|
| Osc Env Amount without Env To Pitch on an analog wave | the oscillator envelope drives only the FM and wavetable paths, not the pulse width (`synth/render.rs`, code reading). It affects the stored value too, not only the Morph. Sine-Saw Plk Whl and Distorted Whl II change nothing with this depth alone. Not ported: the firmware law for that path is not measured |
| Wormhole Organ synth C, filter frequency depth 97 | no change in the four note render, not diagnosed |
| Depths on a unit that is off | the engine drops them for a disabled FX unit (s3); silent either way |
| Physical panel wheel and pedal jack | not observed: the three sources were driven as MIDI (CC1, CC11, channel aftertouch). The morph group cells stayed zero in the emulator, so the path from the panel controls to the group value is ASSUMED to follow the same law |
| Organ drawbars, Leslie speed, arp rate, `kCCValue1/2` | no factory program morphs them (s3); not played |

## Implications

1. On the factory bank the engine holds every depth the firmware loads on an enabled layer or unit (s3).
2. The Fx1 rate and arp range ports are verified against the firmware and stay opt-in until the owner approves a default change.

## Follow-ups

1. Fx2 rate: trace which `kFx2Type` rounds and which interpolates, then carry the fraction into the continuous ones.
2. Measure the firmware's Osc Env Amount path on an analog wave.
3. Capture the ARM's ZIG ZAG arpeggio walk; then the FM Harpies Range Morph can be played.
4. Hardware recording of the panel wheel and the pedal jack.
