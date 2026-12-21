# B3 above 2 kHz: the LLE lane against the native render, stage by stage

- **Checked:** 2026-12-20
- **Data behind the tables (committed, derived numbers only):** [organ-hf-gap-and-oq20.json](data/organ-hf-gap-and-oq20.json) (ablation with and without the preroll, hardware energy shares). Local-only inputs: the factory backup, the `lle_golden` and native WAVs, the Part A video.
- **Sources (local, never committed):** the census work dir of PR 975 (`lle_golden --scenario pno-key` WAVs of `B3 Old Forest`, `pno1` lane and host, plain config), the factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `crates/nord-tools/src/bin/organ_hf_probe.rs` (new), `tools/compare_core_lle.py`, `tools/emu_vs_hw.py` with the Part A video `_zksT69H30c` (clip `B3 Chords n Solo`, 238 s, 25 s), `docs/research/data/emu_vs_hw_organ_click.json`. Prior notes: [b3-leslie-dark](b3-leslie-dark.md), [b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md), [core-vs-lle-audio](core-vs-lle-audio.md) s9. Numbers only, no audio or firmware byte is committed.
- **Question:** the LLE parity census reads the B3 LLE lane 40.5 dB under the native render in 2 to 8 kHz. Is the missing energy a defect of the LLE (harness, missing stage) or of the native core (Leslie, tonewheel, key click), and which stage carries it?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Census reproduced | LLE `pno1` lane minus native default (the `compare_core_lle.py` sign), high band 2 to 8 kHz: **-40.6 dB** (census -40.5), mean shape error 14.1 dB; this render starts the note at frame 0 (no preroll) | VERIFIED (run, s2) |
| Cause | **Not an LLE defect and not a tonewheel or Leslie-FIR0 defect.** The LLE lane is the firmware organ chip output before the FX chip, the native render is the whole program (organ layer + FX rack). The native-only stages carry the energy. The -40.6 dB is the whole-window band of `compare_core_lle.py`; the table below is its held window (0.0875 to 0.2375 s after the note-on), which reads -24.3 dB for the same no-preroll render and -31.9 dB with a 480-frame preroll (rack bypass settled; whole window -39.4 dB), so the high-band number moves with the window and the note-on state, and only values of one window compare: the key click alone is 16.9 of the 31.9 dB, the FX rack alone 21.7 dB, click, percussion and crosstalk off leave -12.4 dB, the rack off as well leaves **+0.2 dB** (shape error 6.4 dB) | VERIFIED (run, s2) |
| Native bare source against the LLE lane | with key click, percussion, crosstalk and the rack off, the native B3 source is 0.2 dB below the firmware lane in 2 to 8 kHz and 2.0 dB above it in RMS (LLE minus native = +0.2 and -2.0 dB), shape error 6.4 dB against 14.0 dB | VERIFIED (run) |
| Which of those stages the firmware has | the key click is **ASSUMED** (TD-04, `organ/keyclick.rs`: a noise burst through a 1.8 kHz bandpass, 2.5 ms); the firmware organ lane has no click (the LLE lane has nothing above 2 kHz except two partial lines at 2633 and 3954 Hz). Crosstalk (-42 dB bleed) and the pickup are ASSUMED too. The percussion partials sit in 400 to 1000 Hz | VERIFIED (lane), the native constants ASSUMED |
| Against the hardware | the lane is not the hardware: on the B3 clip (merged Transkun stream, 96 notes, run today) the **hardware is brighter than the native render** above 1.5 kHz (energy share 1.5 to 3 kHz -13.1 dB hardware, -26.2 dB native; 3 to 8 kHz -24.3 against -33.2) and the native render without the click is darker still (-28.9 and -37.0). So the hardware has HF energy that neither the LLE lane nor the native chain without the click carries; the click moves the render the right way and is not the excess | VERIFIED (run, s3), cause of the remaining 9 to 13 dB open |
| Fix | **none to the default.** Opt-in diagnostic switch `--organ-key-click on\|off` (`render_opts_organ_click.rs`, test `off_changes_the_note_on_transient_of_a_b3_render`) and the probe `organ_hf_probe`; `render_hash` unchanged (no default moves). The click stays ASSUMED and on | VERIFIED (tests) |

## 2. Ablation against the LLE lane

`B3 Old Forest`, note 60, velocity 100, 24,000 frames, key held 12,000; native by `organ_hf_probe` (product defaults, `--off` list), LLE `pno1` lane of `lle_golden --scenario pno-key` (12,000 ticks, plain). `tools/compare_core_lle.py` bands, **LLE lane minus native**, dB (negative = the LLE lane has less); the probe renders 480 silent frames before the note-on and drops them, for every variant, so the rack bypass (240-frame fade from fully wet) is settled before the measured note (review of #983).

| Native stages off | high 2 to 8 kHz | air 8 to 16 kHz | RMS | shape error |
|---|---|---|---|---|
| none (product default) | -31.9 | -10.7 | -6.9 | 14.0 |
| click | -15.0 | +5.3 | -6.8 | 5.0 |
| percussion | -31.9 | -10.9 | -6.8 | 15.1 |
| crosstalk | -31.8 | -10.7 | -6.9 | 14.0 |
| rack (FX, Leslie, Amp) | -10.2 | -20.6 | -2.4 | 11.4 |
| click, percussion, crosstalk | -12.4 | +8.2 | -6.7 | 6.1 |
| click, percussion, crosstalk, rack | **+0.2** | +7.2 | -2.0 | **6.4** |

(`rotary` is a no-op here: the Leslie of the program runs in the rack, `organ.rotary_enabled` is the engine's own rotary.) Sign convention of the census: negative = the LLE lane has less. The two stages that remove the gap are native additions, so the gap measures what the native render adds to the firmware lane, not what the LLE lacks.

## 3. Hardware clip

`tools/emu_vs_hw.py --spec docs/research/data/emu_vs_hw_organ_click.json --events-from transkun --merge-gap 0.3`, variants `default` and `click-off`. Energy shares of the whole clip (re 20 Hz to 20 kHz, dB):

| | 120-400 | 400-1500 | 1.5-3 kHz | 3-8 kHz | 8-20 kHz |
|---|---|---|---|---|---|
| hardware | -1.6 | -6.0 | -13.1 | -24.3 | -68.5 |
| native default | -3.1 | -3.0 | -26.2 | -33.2 | -42.5 |
| native `--organ-key-click off` | -3.1 | -2.9 | -28.9 | -37.0 | -53.9 |

The tool's own band deltas for the same run (default presence -12.2, brilliance -9.5 dB re RMS; click-off -13.9 and -2.1) disagree with these shares for 3 to 8 kHz in the click-off row; the cause was not isolated (the tool windows the clip, the shares use the whole file). The committed [b3-leslie-dark](b3-leslie-dark.md) value for the same stream (presence -3.0, brilliance +1.3) is the **legacy float B3 path**: the same run with `--legacy-b3` reproduces that row exactly (sub +10.4, low -1.4, mid +4.1, presence -3.0, brilliance +1.3, RMS +3.5, centroid +29 Hz), while the product default gives presence -12.2 and brilliance -9.5. The drift is the D225 flip (commit `300592b40`, 2026-12-17, `B3Wheels` with `K` as the B3 default), which post-dates the 2026-11-22 note; no other stage moved these two bands (tool against old tool: identical, old `emu_vs_hw.py` of the note's commit with today's `ns4` gives the same default row). The `click-off` brilliance of the tool (-2.1) is not explained and is not used.

## Implications

- The census high-band row is closed: the 40.5 dB (whole window; held window 24.3 dB, 31.9 dB with the preroll) is the native key click (16.9 dB with the preroll, 21.8 dB without), the rack (21.7 dB with the preroll, about 12 dB without) and percussion / crosstalk, against a firmware lane that is the organ chip alone. The LLE lane is not missing a stage for this comparison; a lane to host comparison needs the program FX in the LLE (ns4-xic0).
- The hardware wants more HF than both; the candidates are the FX rack the LLE does not run (Amp drive, Leslie horn) and a real contact click. Neither can be tuned from this clip (note stream and Leslie state unknown); no default moves (D22).

## Follow-ups

1. D225 made the B3 clip 9 to 11 dB darker in 1.5 to 8 kHz than the legacy path (presence -3.0 to -12.2, brilliance +1.3 to -9.5) while the level and the lane match the firmware: the firmware wheels lane is darker than the hardware above 1.5 kHz, as the LLE lane shows. Whether D225's guard included this clip is not checked here; owner decision (D22).
2. A single-note B3 recording (drawbars `888000000`, percussion off, Leslie off) would give the click and the pre-rack spectrum directly; command: `ns4 render-patch` with the same program and `--organ-key-click on|off`, compared with `tools/compare_core_lle.py`.

Reproduce:

```bash
CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 build --release -p nord-tools --bin organ_hf_probe
organ_hf_probe "Program/Bank A/B3 Old Forest.ns4p" <factory .ns4b> out.wav --off click,fx
```
(use `--off click,perc,crosstalk,rotary,fx` in any subset; then `uv run python tools/compare_core_lle.py out.wav <LLE pno-key pno1 wav> --core-off 0.25 --lle-on 0.0625 --lle-off 0.3125 --f0 130.8128`; the LLE WAV is `lle_golden --scenario pno-key --ticks 12000 --wav` on the EEPROM of the program, see `lle-parity-census.md` of PR 975.)
