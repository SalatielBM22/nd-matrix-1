# Vox tone / wave word (drawbar 9): the missing 1.5 to 8 kHz of the Vox path

- **Checked:** 2026-12-05
- **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` (ARM, `tools/arm_vox_tone.py`), `tools/emu_vs_hw.py` (video `_zksT69H30c`, segment `organ_vox`, `--confirmed-only`, factory `.ns4b` v1.66), `ns4` release build of this branch. Builds on [organ-post-stage](organ-post-stage.md) s4, [organ-vox-start-state](organ-vox-start-state.md) s4, [organ-vox-click](organ-vox-click.md), [organ-presence-gap](organ-presence-gap.md).
- **Question:** the oracle-exact Vox bank (`0x12272D` + `0x1229B3`) is 7 to 10 dB under the hardware clip at 1.5 to 8 kHz and the stage is already ported. Which firmware input of that stage does the Rust path leave at its install value?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| The 9th Vox drawbar is not a level | `0xC0228E00` case id 8 (`0xC0228E4C`) indexes a 9-entry table (`0xC0228E58`) with the drawbar value `v` (0..8). Every case loads three constants, stores two of them to `[this + 0xDE4]` / `[this + 0xDE8]` and sends **two DSP words**: `DM(0x95FC6)` = `r1 / 2^23` and `DM(0x95FC7)` = float `[this + 0xDE8]` (record 0; records 1..3 use `0x95FD2/3`, `0x95FDE/F`, `0x95FEA/B` from the tables `0xC0443D90` / `0xC0443DD8`, the other 14 entries are 0) | VERIFIED (listing, `python tools/arm_vox_tone.py bank0_CODE.bin`) |
| What the two words are | `G + 0` and `G + 1`, the gain targets of the output stage `0x1229B3` (`y = (out_3 g1 + out_1 g2) * 0.090075 * gain`, [organ-post-stage](organ-post-stage.md) s4). Section 1 is the DC blocker (`SECTIONS[0]`), sections 2 and 3 the two low-passes (corners 340 Hz and 1.1 kHz), so `g2` mixes in the **unfiltered** path. The install state `1.0 / 0` is tone value 0; the Rust path had pinned it there for every program | VERIFIED (listing, bit-exact model), role of the words by address ASSUMED until the LLE run shows the ARM write |
| Targets per value | `v`: `G+0` / `G+1` = 0: 1.0 / 0; 1: 1.0 / 0.0414; 2: 0.6668 / 0.0811; 3: 0.6668 / 0.1700; 4: 0.6668 / 0.2506; 5: 0.4524 / 0.2506; 6: 0.3010 / 0.2506; 7: 0.2158 / 0.2506; 8: 0 / 0.3758 (exact words in `vox_output::TONE_TARGETS`) | VERIFIED |
| Effect, dry, chord C4 E4 G4 (drawbars `8 8 8 4 2 2 0 3 x`, 2 s, share of the total power) | presence 1.5 to 3 kHz: -21.7 (x = 0), -15.6 (4), -8.8 dB (8); brilliance 3 to 8 kHz: -41.0, -22.7, -16.9 dB. Tone 4 (the program value) is +6 dB presence and +18 dB brilliance over the install value | VERIFIED (run, scratch test, not committed) |
| Video check, `organ_vox`, emulator minus hardware, dB re RMS (`vox` + `--organ-level firmware`, Twin amp default) | **tone 0 (before): sub +2.8, low +1.2, mid +2.5, presence -6.3, brilliance -9.2, RMS -0.1. tone 4 (the program, after): sub -2.9, low -4.5, mid -3.0, presence +0.8, brilliance +3.1, RMS +4.9.** Presence closes (-6.3 to +0.8), brilliance goes from -9.2 to +3.1, the legacy default reads presence +0.1 and brilliance +1.8 | EMPIRICAL (one lossy clip, 11 s) |
| Level | the tone word adds the unfiltered path, so the RMS rises 5.0 dB (-0.1 to +4.9). The Vox share of the `K` fit ([organ-output-law](organ-output-law.md) s4) therefore drops from about 9.9 to about 5 dB: the three clips need +11.3 (B3), +5 (Vox), +8.2 (Pipe) and one constant `K = 2.8` no longer centres them. `K` is not changed here | EMPIRICAL |

## 2. Method

```text
python tools/arm_vox_tone.py C:/tmp/lledir5/arm/bank0_CODE.bin           # the 9 target pairs
python tools/emu_vs_hw.py --video <PART A webm> --backup <factory .ns4b> --ns4 <release ns4> \
    --spec <spec with variants vox_tone0 (edits organ.drawbars_a[8] = 0) and vox_tone4> \
    --workdir <scratch> --only organ_vox --confirmed-only
```

Both variants use `--tone-source vox --organ-level firmware`; only drawbar 9 differs (the program value is 4: drawbars `8 8 8 4 2 2 0 3 4`). Rust: `VoxOutput::set_tone(v)` picks the targets, the gains glide to them with the firmware step (`0.001` per frame), `OrganLayer::render_vox_frame` passes `drawbars[8]`.

## 3. Reading

- The "organ-side stage" the earlier notes could not find ([organ-presence-gap](organ-presence-gap.md) s4: nothing in the listings carries 1.5 to 8 kHz content) is the **mix of out_1 and out_3 by the tone word**, which the ARM writes per program. The bank, the sections and the weights were right; the program input was missing. The earlier ablations that changed only the amp could not see it.
- The hardware Vox clip is brighter than the Rust path because its program has tone 4; programs with tone 0 (the 20 slots of the default program) stay as before.
- Remaining Vox gaps with the tone word on: mid -3.0 and low -4.5 dB (re RMS, so they follow the +4.9 dB RMS rise: the level, not the shape), attack 86 / 66 ms and the T60 of the room.

## 4. Evidence for the default decision (D22), Vintage Vox J3 clip

`tools/emu_vs_hw.py --only organ_vox --confirmed-only`, emulator minus hardware, dB re RMS (RMS column absolute), 8 to 20 kHz not scored. "default" is the Legacy Vox path; the other two use `--tone-source vox --organ-level firmware` and differ only in drawbar 9.

| Variant | sub | low | mid | presence | brilliance | RMS | attack hw / emu ms | score |
|---|---|---|---|---|---|---|---|---|
| default (Legacy), before | -4.2 | -4.0 | +1.1 | +0.1 | +1.8 | +10.5 | 86 / 22 | 2.25 |
| `vox`, tone 0 (install state, before this PR) | +2.8 | +1.2 | +2.5 | -6.3 | -9.2 | -0.1 | 86 / 53 | 4.39 |
| `vox`, tone 4 (program value, after this PR) | -2.9 | -4.5 | -3.0 | +0.8 | +3.1 | +4.9 | 86 / 66 | 2.84 |

D22 criteria for flipping `ModelDefault` on `Vox` to the firmware source:

| Criterion | Status |
|---|---|
| (1) algorithm VERIFIED against the oracle | met: bank 0.16 dB, output stage golden, tone table bit-exact |
| (2) the program to engine mapping VERIFIED | partly: the drawbar 9 to tone word table and the drawbar 1..7 to level slot map are listings; the identity map from the program's drawbar to the setter value is ASSUMED (no ARM harness run with a Vox edit), the key-down tick length is ASSUMED |
| (3) re-baseline `render_hash`, list the changed segments | not done (nothing flipped); a flip changes every Vox program render |
| Video bar (bands near 3 dB, RMS near 3 dB) | presence and brilliance pass (+0.8 / +3.1), mid -3.0 and sub -2.9 sit on the bar, **RMS +4.9 fails**, attack 66 against 86 ms |

**What the owner decides:** (a) flip Vox to the firmware source now and accept RMS +4.9 dB, (b) re-centre the organ level `K` first (Vox alone would take about -5 dB, B3 and Pipe need more, so a per-model `K` or the real level stage is needed), or (c) keep it opt-in until the LLE Vox lane (`C:/tmp/voxrun`, lane peak -24.2 dBFS, 2 to 4 / 4 to 8 kHz share -20.5 / -32.6 dB, dry) is compared with the native dry output of tone 4 and confirms the level and shape. Recommendation: (c), then (b); the data above does not justify a flip yet.

## 5. LLE confirmation (reported by the lle-fx-chain session, PR 841, `lle-fx-stage-install.md` rounds 34 to 39)

In the LLE boot of Vintage Vox J3 the ARM posts `DM(0x95FC6/7)` = 0.6668 / 0.2506 at pass 298, the pair this note decodes for tone value 4. EMPIRICAL (report of another session, not re-run here). The lane (dry) is within about 4.6 to 6.2 dB of the native render from 500 Hz to 8 kHz and 9.3 dB above native at 8 to 16 kHz; its peak is -24.2 dBFS against -6.1 native (native has the Twin amp, the LLE has no program FX). The level comparison needs the native dry output, not the amped one.

## Implications

- `ToneWheelSource::Vox` now reproduces the presence and brilliance of the clip within 3.1 dB; the remaining blocker for a default flip is the level (`K`, RMS +4.9 dB) and the owner's OK (D22).
- The LLE chain must carry the same writes: `DM(0x95FC6)` and `DM(0x95FC7)` take the pair of the program's tone value; if the LLE Vox is dark, the ARM message of drawbar 9 (`0xC0228E4C`) did not reach the DSP.

## Follow-ups

1. LLE: the two ARM posts are confirmed (s5); measure the dry native output of tone 4 against the lane at equal notes.
2. Re-centre `K` (or find the real level stage) with the tone word in: the Vox clip needs about +5 dB where B3 needs +11.3 dB.
3. A second Vox clip with another drawbar 9 value to check the table against hardware (one clip, value 4, is the only evidence).
