# `NS4_LLE_SY_LAYERS=1` measured on layer B and C SAMPLE programs (2026-12-17)

- **Correction (2026-12-22, D1104):** SY frame words 2..5 are voice slots 1 and 2 of the first synth core, not layers B and C, and the frame goes to the synth cores, not to FX ([lle-fx-routing](lle-fx-routing.md) section 5). Read the layer statements below with this in mind.
- **Checked:** 2026-12-17, OS v1.66, base `main` after PR 903, branch `feat/lle-engine-run-layer-bind`.
- **Sources (local, never committed):** `C:/tmp/lledir3` images (`bank0_CODE.bin`, `bank0_SRAM.bin`, `boot_log.jsonl`, `PNO/`, `SMP/`, `SY/`, stand-in `arm/sample.nsmp4`) plus `FX/core1_sram.bin`, `core2_sram.bin` from `target/fw168/sram66/0_FX`; seven factory programs (`factory_programs/Program`) put into the EEPROM Store record with `tools/arm_program_load.build_image`; `ns4 render-patch` with the factory backup for the native side. Code: new `lle_engine_run --sample`, `nord_lle::sample_bind_at::BindAtArm`, `nord_lle::sample_pcm::ring_pcm`. Tools: `tools/compare_core_lle.py`. Follow-up of [sample-sy-slots](sample-sy-slots.md) (D310 opt-in route).
- **Question:** what does the firmware's own routing of SY frame words 2..5 (flag on) change in the Rust LLE audio of a program whose SAMPLE sits on layer B or C, and does the native core need an adjustment?

Tags: **VERIFIED** reproduced by a command below, **EMPIRICAL** measured in this harness, **ASSUMED** reading.

## 1. What was added: `lle_engine_run --sample FILE [--sample-bind-after TICK]`

The ARM has no storage model, so the firmware never loads a sample. `--sample` wraps the booted `Arm0` in `BindAtArm` (the golden `sy-key` stand-in: `bind_samples` binds the same `.nsmp4` to **every SAMPLE-flagged layer**, A, B and C, at tick 200 by default, with the IRQ delay and the ASSUMED pitch-entry stand-in) and gives the `sy` chip the decoded stroke of key 60 velocity 100 as its voice ring (`ring_pcm`, `PcmFeed`). Needs `--boot-log` and `--volume`, as every audible run. Tests: `sample.rs` and `args.rs` unit tests (option parsing, `--no-arm` conflict, bind tick default, missing file, no SY chip). Provenance of the stand-ins is that of `golden/fw.rs` (`SAMPLE_BIND_TICK` EMPIRICAL, ring constants EMPIRICAL, one stroke for every program ASSUMED).

Why the earlier route did not work: `--library` calls `bind_piano` (a `.npno` for a piano layer); at the time of this measurement `golden` built its replay bus without reading `NS4_LLE_SY_LAYERS` (fixed later in D350: `golden/run.rs::replay` now honors `NS4_LLE_SY_LAYERS=1` for both `AudioBus` and `ThreadedBus`, and `golden/fw.rs::fingerprint` includes it). Only `LleEngine::new` read the flag when these runs were captured, so the run had to be `lle_engine_run`.

## 2. Results (2,500 ticks, note 60 at tick 312 off at 2,200; host and `fx1` input are LLE words, peaks)

Command (per program, flag 0 and 1; `$D` holds the images plus the program's `arm/eeprom.bin`):

```bash
NS4_LLE_SY_LAYERS=1 lle_engine_run --dir $D --ticks 2500 --runs 1 --note-on 312:60:100 --note-off 2200:60 \
  --boot-log $D/boot_log.jsonl --volume 127 --sample $D/arm/sample.nsmp4 --wav out.wav
```

| Program | Sample layers | Host peak, flag off | Host peak, flag on | `fx1` input peak, flag on | SY node out (words 0, 1) |
|---|---|---|---|---|---|
| Acoustic Guitar (control) | A | 0.059175 | 0.059175, same digest | 0.561 (same as off) | 0.5715 |
| Glass Pad | B | 0 (digital silence) | 0.002560 | 0.04922 | 0 |
| Pillow Fight | B, C | 0 | 0.005228 | 0.05394 | 0 |
| Oo Pad Whl | B | 0 | 0.000046 | 0.000421 | 0 |
| Hangar Choir | B, C | 0 | 0.000037 | 0.000421 | 0 |
| Bell Strings | C | 0 | 0.000034 | 0.000421 | 0 |
| Helium Whl | B (census) | 0.119743 | 0.119743, same | 1.4468 (same as off) | 1.4468 |

| Fact | Result | Tag |
|---|---|---|
| Layer A is untouched by the flag | control host digest `8c57479a917bf14c` on and off | VERIFIED (this run) |
| The route is what makes layer B and C audible | five of the six programs go from digital silence to non-zero host output; the SY node's own output stays 0 (the voice writes words 2..5, not 0..1) | EMPIRICAL |
| Pillow Fight's `fx1` input peak 0.05394 equals the SY frame peak of one stand-in voice | `sample-sy-slots` s1 measured 0.05394 for one voice and 0.10788 for two | EMPIRICAL |
| Oo Pad Whl, Hangar Choir, Bell Strings give the same `fx1` input 0.000421 / rms 0.000196 whatever the program | a number that does not depend on program or layer is not a voice signal; its source is not identified (a residue of the layer port, or a voice that is still in its attack) | ASSUMED, open |
| Helium Whl is audible with the flag off | in this harness its voice writes words 0..1 (SY out 1.4468), unlike the census row that gave word 2; not explained | EMPIRICAL, open |
| A 12,000 tick run (0.5 s) of Oo Pad Whl | host peak 0.000047, `fx1` input still 0.000421; Acoustic Guitar 0.067140 | EMPIRICAL |

## 3. Against the native core (`tools/compare_core_lle.py`, held window)

| Program | LLE flag off | LLE flag on, level vs core | Shape |
|---|---|---|---|
| Glass Pad | silent, "nothing to compare" | peak -21.0 dB, rms -18.4 dB | mean abs diff 9.6 dB, LLE energy only in the sub band |
| Pillow Fight | silent | peak -31.8 dB, rms -30.7 dB | mean abs diff 14.3 dB, LLE energy only in the sub band |

**These two rows do not measure a native error.** (1) The native render plays the program's piano layers (Marimba, White Grand XL, Pearl Upright) and its own samples (Small Choir Fem, Wine Glasses Mellotron, Men+Boys Oo); the LLE run has no piano bound and one stand-in sample (Carina Accordion) for every layer. (2) The pad programs have slow attacks and the window is 0.09 s. (3) The LLE shows almost nothing above the sub band in that window, so its layer B/C path is not yet the note.

## 4. Answer

- **How much the firmware routing changes the LLE:** for a program whose sample is only on layer B or C the SY writes words 2..5, and without the route the Rust LLE is digitally silent (5 of 6 programs run here); with `NS4_LLE_SY_LAYERS=1` it carries energy to FX1 (Glass Pad and Pillow Fight at the level of one stand-in voice; three programs only at a constant 0.000421 that is not yet explained). Layer A programs do not change. This confirms D310's expectation at the host buffer, not at the DAC level of a real sample.
- **Does the native core need an adjustment for the layer B programs?** Not decided: no run here separates a native level error from the missing piano, the stand-in sample and the pad attack. No native code changed; no opt-in was added. The census row of "33 programs with a layer B" ([chain-tap-census](chain-tap-census.md) row 10) is **piano** layer B programs (D216, D235), not SAMPLE: SAMPLE programs with a layer B or C sample are the six of [sample-sy-slots](sample-sy-slots.md) plus the 53 that also have one on A.

## Implications and follow-ups

1. The sample bind for B and C works in `lle_engine_run` (`--sample`); flipping `NS4_LLE_SY_LAYERS` stays opt-in, no default change.
2. To settle the native question: bind each program's **own** sample (flash mount, [ffs-mount](ffs-mount.md)), bind the piano layers too (`--library` and `--library-layer`), and hold for at least one pad attack (about 1 s), then compare the level and shape per layer.
3. Find the source of the program independent 0.000421 on the layer B/C bus and the Helium Whl word 0 write.
