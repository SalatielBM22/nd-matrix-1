# Piano Unison and Dyn Comp in the ARM

Checked date: 2026-12-22.
Sources: OS v1.66 ARM image (run in `tools/arm_keydown.py`), `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (local), Manual p.25-26.
Question (OQ73): what do Piano UNISON 1-3 and DYN COMP 1-3 make the ARM send to the sound chips?

## Method

`tools/arm_piano_unison.py` applies `Edt_Pno_kUnison` (`0x15D`) or `Edt_Pno_kDynComp` (`0x15E`) through the handler of the piano value store, sends a note-on over UART2 and records the voice words.

```bash
uv run --with unicorn --with capstone python tools/arm_piano_unison.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap --ns4b ".reference/<backup>.ns4b" --npno "Piano/Grand/Velvet Grand Med 6.1.npno" --notes 60,62 --values 0,1,2,3
```

## Unison (VERIFIED ARM run)

| Quantity | Off | Level 1 / 2 / 3 |
|---|---|---|
| Voices of the note | 1 or 2 | the same voices, detuned `+1 / +2 / +3` cents |
| Added voice | none | one: next root above the note's root (same root at the top), `-1 / -2 / -3` cents |
| Pan words, note's voices | `0x70, 0x70` | `0x5A, 0x26` |
| Pan words, added voice | | `0x26, 0x5A` |

* The added voice uses the layer 0 level law and the tuning of its own root key.
* Class 4 (Clavinet) keeps `0x70, 0x70` on both, but still adds the detuned voice.
* Velvet Grand, note 60: step ratios `0.80664` off, `0.80711, 0.80711, 0.67791` at level 1.

Coverage: notes 21, 36, 60-65, 96, 102, 103, 105, 106, 108 on Velvet Grand; note 60 on one `.npno` of each of the other classes in the factory bank (Electric, Upright, Clavinet, Harpsichord, Digital, Grand Sml, Misc).

The core's added voice (root and level) equals the ARM's on Velvet Grand notes 21, 36, 60, 62, 65, 96, 105 and 108 at velocity 90 (one-off check with a temporary test).

## Dyn Comp

`Edt_Pno_kDynComp` 0 against 3 at velocity 20, 90 (Velvet Grand, Astoria Grand) and 20, 127 (Velvet Grand, Wurlitzer 1; velocity 90 for Astoria): the ARM words of a note-on are equal except voice-slot addresses. So Dyn Comp does not change a voice's level, step or decay word in this run. This agrees with the LLE, where Dyn Comp changes nothing ([lle-layer-gain-slopes](lle-layer-gain-slopes.md)). It does not show what the instrument does.

### Dyn Comp, second pass (2026-12-22): no sound word at edit, load, note or recall

The run above kept only the note-on words, so a word sent at the edit itself would have been lost. This pass keeps them all (same OS v1.66 ARM image, `Velvet Grand Med 6.1`, a v6 piano, which p.25-26 requires; `tools/arm_piano_dyncomp.py`, procedure below).

| Checked, Dyn Comp 0 against 3 | Result | Tag |
|---|---|---|
| Messages at the edit (`Edt_Pno_kDynComp` through the piano value store) | 3 identical words | EMPIRICAL |
| Messages at piano load, select and note-on, velocity 20 and 127 | about 500 each (the count moves with the tick the window starts on); the only differences are voice-slot addresses and pointers, as many as between two runs at 0 | EMPIRICAL |
| Program recall, `dyn_comp` 0 against 3 (`tools/arm_bulk_tables.py capture`, all chips, FX included; no piano library in this run) | 95,603 log lines, identical | EMPIRICAL |
| Stored field | the value lands in RAM (program copy `0xC055B154`, store word `0x9103DAB0`, persist block `0x98000000`) | EMPIRICAL |
| ARM readers of the stored field (memory-read hooks on `0x9103DAB0`, `0xC055B154`) | none besides the block compare and copy routines, at note-on or load | EMPIRICAL |

Procedure (all inputs local and git-ignored; `$A` is the directory with `bank0_CODE.bin`, `bank0_SRAM.bin` and `eeprom.bin` from `tools/arm_store.py store`).

```bash
# Edit, piano load, select and note-on: 0 against 3, with 0 against 0 as the noise floor; readers of the field
uv run --with unicorn --with capstone python tools/arm_piano_dyncomp.py live \
  target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap \
  --ns4b "<backup>.ns4b" --npno "Piano/Grand/Velvet Grand Med 6.1.npno"
# Program recall: p0.ns4p and p3.ns4p, then for each
uv run python tools/make_program_eeprom.py $A/eeprom.bin p0.ns4p e0.bin
uv run --with unicorn --with capstone python tools/arm_bulk_tables.py capture \
  $A/bank0_CODE.bin $A/bank0_SRAM.bin --out cap0 --eeprom e0.bin
uv run python tools/arm_piano_dyncomp.py logs cap0/boot_log.jsonl cap3/boot_log.jsonl
```

`p0.ns4p` and `p3.ns4p` are one factory program (Pillow Fight) rewritten with `nord_core::cbin::ProgramDecoded` (`from_cbin_file`, then `to_cbin_file_like`): piano layer A on with `dyn_comp` 0 or 3; piano layer B, the three synth layers, both organ layers and the split off. The stored-field addresses `0x9103DAB0` and `0xC055B154` came from a RAM diff after the edit at 0 and at 3 (v1.66 literals).

**Piano version (2026-12-22).** The manual (p.25) limits Dyn Comp to version 6 sounds. All 38 `.npno` files of the v1.66 factory bank are named 6.x and carry format word `0x464` after `CNSP`, `Velvet Grand Med 6.1` included, so the run used a v6 sound (file read, EMPIRICAL). The firmware's own availability check was not located: `0xC00B276C` compares the format word with older ranges but is not tied to Dyn Comp. So a gate closed in this rig is unlikely, not excluded.

So there is no routine to port: on these paths the ARM never turns Dyn Comp into a sound word, for PNO, SMP or FX. `firmware_dyn_comp` (D450) matches that. Not covered: OS v1.68, the physical panel path if it differs from the value store handler, and the instrument itself.

## Implications

* `PianoLayer::firmware_unison` / `--piano-unison-fw` reproduces the voices, detune and pan ratios. Default unchanged (D22).
* ASSUMED: gain is linear in the pan word (`0x5A / 0x70`, `0x26 / 0x70`), and the first word of a pair is the left channel.
* The core's fixed 3.5 / 7.0 / 11.5 cents stay as the default and have no firmware support.

## Follow-ups

* Confirm pan law and channel order on the PNO receiver (LLE or hardware capture). The LLE's out-of-phase channels under Unison 1 (D450) are not explained by these words.
* Dyn Comp on hardware: record one v6 piano note, soft and hard, at Dyn Comp off and 3 (OQ73).
* Piano version and size gating (bean `ns4-pn7u`).
