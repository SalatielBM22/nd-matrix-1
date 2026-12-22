# Reverb leftovers: tap word origin, type 6, Spring colour, hardware tail

- **Checked:** 2026-12-07
- **Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (OS v1.66), the settled snapshot, the `unicorn` harness (`tools/fx_clients.py`, `tools/arm_edit_capture.py`), `target/DSP/dsp_image_0_FX.bin` with `sharc-fx` (oracle). Derived data committed: [data/fx-reverb-tapprobe.csv](data/fx-reverb-tapprobe.csv), [data/fx-reverb-type6-words-derived.csv](data/fx-reverb-type6-words-derived.csv), [data/fx-reverb-spring-probe.csv](data/fx-reverb-spring-probe.csv). Builds on [fx-reverb-colors](fx-reverb-colors.md) (D91), [fx-reverb-names](fx-reverb-names.md), [reverb-stage-gain](reverb-stage-gain.md) (D157), [core-vs-lle-audio](core-vs-lle-audio.md).
- **Question:** audio item 7 / OQ21c left four items open: the origin of the committed tap words, reverb type 6, the Spring colour words, the hardware tail clip. Where does each stand, and what does native do against the LLE?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Origin of the tap words | The ARM computes them: the type switch calls `0xC020FECC` (a 1,957 instruction soft-float routine) with the reverb record (`[obj + 0x04]` size index = `type / 2`, a T60 table `0xC02BB530` of 0.58, 0.69, 0.78, 0.98, 1.19, 1.29, 1.42 s, and the two line lengths `[obj + 0x34]`, `[obj + 0x38]`) and stores the 64 word block (`0x94384 ..`) from its stack. The booted harness never runs the module install that sets the two line lengths, so both are 0: `-40 / 0` gives `-inf`, the float to int saturates and the block becomes `0x80000000, 0x7FFFFFFE, 0xFFFFFFFE ...`. That is the "initial block" of [fx-reverb-colors](fx-reverb-colors.md) s3 and of the type 6 CSV: a harness artefact, not firmware data | VERIFIED (run: `tools/fx_rvb_tap_probe.py`; with both fields set the tap words of all nine committed types come out equal, 23 of the 41 compared words per type, every one except the 18 list pointer words; the same value for any `[obj + 0x38]` of 0xA000 or more, 0x5000 for types 2 to 4) |
| The other 18 table words | The list pointer words (`0x9438E ..`, flagged `0xC000....` / `0x3FFF....`) differ from the committed ones by exactly `[obj + 0x38] / 4` (0x1400 at 0x5000) plus the flag. Their true field value is not recovered (the committed words fit a field value the taps do not allow), so they stay as committed | VERIFIED (difference), open (field value) |
| Type 6 (Stage, no variation) | Same generator, same tap block as type 7 (0 of 10 tap words differ), and 5 instance words differ: `0xC1A79`, `0xC1A89` (`0x1828D` against `0x3051A`), `0xC1A7C`, `0xC1A8C` (`0x420AE333` against `0x430AE333`) and `0xC1A8A` (0 against `0x80000000`); type 6 carries the length values of Room (type 4). The 64 words of type 6 are type 7's committed words with those 5 replaced. Oracle golden for type 6 (3,600 and 30,000 calls, impulse and noise): first output at call 1219 like type 7, hash recorded in `fx-rvbmulti-golden*.csv`. The multi-tap port now covers type 6 behind `FirmwareFx::reverb` (opt-in, D22 unchanged) | VERIFIED (words by run, port by `tests_fw_rvbm_golden.rs`, `tests_fw_rvbm_long.rs`), ASSUMED (the 18 pointer words equal type 7's, as in the probe run) |
| Colour words of the pair types | **D91 bug found.** The delta table for types 7, 9, 11 (Chorale) held 6 table words (`0x9438E`, `0x94390`, `0x94391`, `0x9439F`, `0x943A1`, `0x943A2`) taken from the saturated block: identical for all three types (`0xBFFFFFBC`, `0x40000046`, `0xBFFFFFBA`), and they overwrote the right tap table on Dark and Bright. Rebased on the committed words (`fx_rvb_colors.py --capture ... --rebase`): the change is a few tens of words (`0xC0001452` to `0xC0001420` for type 7), not a different table. The "up to 36 %" tail change of D91 (type 7: 0.995 s Normal, 1.35 s Dark) came from these words: the real tails move at most 9 % (type 4 0.828 s Normal, 0.763 s Dark; type 7 0.995, 0.983, 0.983) | VERIFIED (run, `tests_fw_rvbm_color.rs` tails) |
| Spring colour (types 0, 1) | The colour handler writes 39 words; against the type block only 5 words differ (`0xB2446 .. 0xB244A`, the output filter words, 6 for type 1 Bright with `0xB242F`). Values in [data/fx-reverb-spring-probe.csv](data/fx-reverb-spring-probe.csv). Not ported: the words sit on the synth unit row (`0xB2428 ..`) and the `FwReverb` words are keyed by the organ context `0xB27E8`; the row offset mapping is not established | VERIFIED (words), open (port) |
| Hardware tail clip | **Blocked on a clip.** No clip in the repository isolates a reverb tail. The firmware routine tails are 0.52 to 1.34 s (T60, all ten types, three colours, `tests_fw_rvbm_color.rs`), the engine FDN 3.4 s (Hall) and 7.9 s (Cathedral). Needed: a held key released cleanly into a dry piano or organ program with Hall and Cathedral at amount 127 (and 38), no pedal | blocked |
| Native against LLE | Not comparable end to end: the LLE host render has FX core 2 silent and the program's amp, Mod 2 and reverb absent ([core-vs-lle-audio](core-vs-lle-audio.md) findings 1 and 5, event `0x6B` sender unknown), so no LLE reverb output exists. The word-for-word comparison is the oracle golden (`sharc-fx`, the same DSP code the LLE runs): port equals oracle for types 2 to 11 | VERIFIED (golden), blocked (LLE end to end) |

## 2. Evidence trail

1. `tools/fx_rvb_color_capture.py` for types 4 and 6 writes `0x94384 .. 0x9438C` from nine consecutive `str` instructions (`0xC0211D5C ..`, stride 0x38) that read the stack slots of `0xC020FECC`; the values are the same after any earlier type (`direct4`, `pre3`, `pre6to4`, `pre8`: identical).
2. A hook at `0xC020FED0` shows `r4 = -inf` at the store (`0xC0210CEC`) and, by call trace, `fdiv(-40.0, 0.0)` at `0xC02102E0`; the zero is `[obj + 0x34] >> 1` and `[obj + 0x38] >> 1` (`0xC02101F4`, `0xC0210238`).
3. Writing both fields at the entry: 23 of 41 words equal the committed ones for types 2, 3, 4, 5, 7, 8, 9, 10, 11 (`tools/fx_rvb_tap_probe.py`, `tests` check there is no saturated word). Below the plateau the taps shrink (type 4: first tap 84 at 0x5000, 104 at 0x2800), above it they are constant.
4. Type 6 against type 7 in the probe: 67 words per type on core 2, 5 differ (instance rows), none in `0x94384 .. 0x943AD`.
5. Spring: `tools/fx_rvb_tap_probe.py --types 0,1`.

## Implications

- The saturated "initial block" is not firmware behaviour; the committed type words (captured earlier from the boot) stay the golden source. Any harness block read for the table (`fx-reverb-type6.csv`, the colour table words before this change) was wrong.
- `kRvbColor` changes the tail by at most 9 %, so colour is a spectral (output filter) choice, not a length choice.
- The remaining distance of the reverb to the hardware is level, tail length and darkness ([reverb-fw-vs-hw](reverb-fw-vs-hw.md)); only the clip can arbitrate.

## Follow-ups

1. Hardware clip (above). With it: decide `FirmwareFx::reverb` into `PARITY` (owner veto by ear stands, D163).
2. Recover the field value behind the committed pointer words (the module install, [arm-part-activation](arm-part-activation.md)).
3. ~~Port the Spring colour words.~~ Done 2026-12-22, opt-in: [fx-reverb-spring-color](fx-reverb-spring-color.md).

## Reproduce

```bash
uv run --with unicorn --with capstone python tools/fx_rvb_tap_probe.py CODE SRAM --cache target/settled.snap --out docs/research/data/fx-reverb-tapprobe.csv
python tools/fx_rvb_type6_words.py
python tools/fx_rvb_colors.py --capture docs/research/data/fx-reverb-tapprobe.csv --rebase
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin --sram DIR
python tools/fx_rvbmulti.py golden DIR/core2_sram.bin --calls 3600     # and --calls 30000 for the long table
python tools/fx_rvbmulti_rust_gen.py
cargo test -p nord-core --lib fx::
```
