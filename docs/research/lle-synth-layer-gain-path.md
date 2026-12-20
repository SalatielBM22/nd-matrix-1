# LLE synth layer gain, pan and FX: what the firmware already does, and the piece that is missing (Boxxx layer A)

- **Checked:** 2026-12-20
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked` ARM image and the DSP SRAM images in `C:/tmp/llesy-noarpA` (Boxxx A:28 with layers B and C off, arp off); `lle_engine_run` (this branch); `ns4 convert` / `ns4 render-patch`; the hardware clip slice `C:/tmp/boxxx-listen/boxxx_C_hardware.wav` (`z0UQuhlwkWI`, 3 to 15 s of the 365 s slice). Background: [lle-synth-voice-path](lle-synth-voice-path.md) (D341), [synth-layer-level-law](synth-layer-level-law.md), [arp-pan-lanes](arp-pan-lanes.md), [host-scale-taps](host-scale-taps.md), [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md).
- **Question:** Which part of the synth layer gain, pan and FX send does the LLE harness still not provide, so that the Boxxx layer A level and spectrum can be compared with the oracle and the hardware?

Tags per `.agents/rules/provenance-in-code.md`. No default changed, no native code touched.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The layer gain is already applied by the firmware path in the LLE.** With `--synth-tap` the FX1 output peak scales as `(v / 127)^2` of the program layer level while the tone chip (pno2) output is bit identical: levels 1.0 / 0.5276 / 0.2 give FX1 peaks 0.036789 / 0.010239 / 0.001426, ratios to level 1.0 of 0.27832 / 0.03876 against the law 0.27831 / 0.03875 (`v` = 127 / 67 / 25). pno2 peak 0.243210 and its node digest `e24818b2d8b3b8a6` are equal in all three. Consumer: FX core 1 rows 17..19 ([synth-layer-level-law](synth-layer-level-law.md) s3), fed by ARM handler `0xC011BB48` (stores `table[7 layer + slot + 0x34]`, sender `0xC023195C`). **No gain stand-in is needed.** | VERIFIED (run, `tools/lle_layer_probe.py law`) |
| 2 | **FX1 gain at unity layer level is 0.1513 (-16.4 dB)**: FX1 out peak 0.036789 over in peak 0.243210. This equals the median +16.7 dB by which the PNO core 2 voice window sat above the native host level in the 159 program census ([host-scale-taps](host-scale-taps.md) s1), so the FX1 stage is what puts the voice record on host scale. | EMPIRICAL (link between two measurements, one run each) |
| 3 | **There is no layer pan to provide.** `ns4 convert` writes a byte identical `.ns4p` for `pan` -1, 0, +1 (`cmp` of `panL`, `panR`, `lv53`), the ARM state digest and all DSP digests are equal, so the synth layer pan of the JSON is not part of the program record (it belongs to the `.ns4y` synth preset writer, `cbin/synth_preset.rs`). The only synth pan is the arp step pan, which is the lane select of the voice record ([arp-pan-lanes](arp-pan-lanes.md), VERIFIED) and is carried by `--synth-tap` because the tap keeps the L / R words. | VERIFIED (run) for the converter and the LLE; whether the hardware has a layer pan control is not shown here |
| 4 | **FX send:** the harness chain `pno2 -> fx1 -> fx2 -> host` already runs; fx1 in peak equals pno2 out peak (0.243210) and the host peak equals fx1 out. Layer FX routing is a firmware path, not a harness gap. | VERIFIED (run) |
| 5 | **The missing piece is the delivery of the program's numeric synth words.** The program filter cutoff and the filter envelope amount never reach any DSP chip in the LLE run: the routed message streams of all seven chips (83,387 words in 3,500 ticks) and the 13,884 writes to the unloaded ORG core 1 are **byte identical** for cutoff 35 Hz and 2,500 Hz (0 differing lines in 7 files plus `unrouted-ORG-core1.msgs`), and the pno2 node digest is the same for cutoff 35 Hz, 2,500 Hz and filter envelope 0. The ARM state digest differs, so the ARM holds the program; it does not push these words after the EEPROM recall. Level and filter on/off do reach the chips (FX1 words and pno2 digest change). The cutoff word `DM(0xE02E9)` is `0xCC000000` then `0x6A000000` (clip, filter open) for every program. | VERIFIED (run, `--dump-msgs` diff) |
| 6 | **The DSP side works when the word arrives.** One injected message `--dsp-message 1400:2:1:0x28B80BA4:0xDC000000` (cutoff word of the Ladder24 knob 16 law, `i` = -36, ASSUMED mapping) turns the layer A output from broadband (spectral peak 4.2 kHz) into 97.7 % of the power below 60 Hz (-0.1 dB re total). The level is then -56.2 dBFS peak because the envelope words are missing as well, so this proves the route, not the level. | EMPIRICAL (one run) |

**Correction after the read-only agy report (`C:/tmp/agy-out/synthcut/REPORT.md`, 2026-12-20):** the harness replays `boot_log.jsonl` for the boot-time DSP writes, and the one in `C:/tmp/llesy-noarpA` was captured on a **blank EEPROM**. Checked here: it holds 0 occurrences of `0xDC000000` and `0x3F152A55`, the Boxxx layer A cutoff and filter-envelope words. The report's ARM trace (not reproduced here) says the real boot recall with the Boxxx EEPROM writes exactly those words (`DM(0xE02E9) = 0xDC000000`, `DM(0xE02F5) = 0x3F152A55`, via `0xC011BD74` and `0xC0017088`), which is the word I injected in row 6. So "the ARM never sends them" is too strong: they are sent at boot but the replayed boot log predates the program. Next step: capture `boot_log.jsonl` with the program EEPROM (`tools/arm_bulk_tables.py::capture_boot` takes no EEPROM today), rerun `lle_layer_probe.py diff`, and expect non-zero lines. The unrouted dump and the layer gain findings are unaffected.

So the layer A spectrum gap (hiss against the 35 Hz thump) is not a gain, pan or FX gap. It is the same open item as [lle-synth-voice-path](lle-synth-voice-path.md) "words may never be delivered", now proved: **the ARM never sends the program cutoff or envelope words in this harness**. What triggers them on hardware (a program select from the panel or MIDI, an edit, the layer client resend path `0xC01CC85C`) is not known; see s5.

## 2. Where each stage lives (reproduce with the commands of s6)

| Stage | Where | Evidence | Tag |
|---|---|---|---|
| Layer gain | ARM `0xC011BB48` stores `(v/127)^2` (organ body `0xC011AC38..98`), sender `0xC023195C`, FX core 1 rows 17..19 multiply the PNO bus lanes (listing `0x1A5B..0x1A86`, one-pole smoother `c` = 0.99) | [synth-layer-level-law](synth-layer-level-law.md) s1 to s3; s1 row 1 of this note (LLE levels) | VERIFIED |
| Arp gate | ORG / PNO core 2 per-node preamble multiplies the slot bus by the smoothed gate float | [gate-float-consumer](gate-float-consumer.md) | VERIFIED |
| Step pan | key word bits at DM `0xC1DCC` (`pc 0xC01D0704`), lane select of the voice record `DM(0xC1F89 + 0x36 c)` | [arp-pan-lanes](arp-pan-lanes.md) | VERIFIED |
| Voice to bus | **not reached in the LLE** (D341 tap stands in): no ARM word installs a slot-bus mix | [lle-synth-voice-path](lle-synth-voice-path.md) | ASSUMED stand-in |
| Cutoff / envelope words | ARM to PNO core 2 `DM(0xE02E8 + 32 L ...)`, chain states `F = 0xC1188`; **not sent after the recall** (finding 5) | this note | VERIFIED (negative) |

## 3. Layer A against the oracle and the hardware (levels and bands)

Band numbers are dB of the band power re the total power (`tools/lle_band_compare.py` style bands, simplified to six). Held note 43, velocity 100. The LLE host rate is 43,402 Hz and the first 50 ms are dropped. The hardware clip is the whole mix (piano, three synth layers, arp) so only the shape of the spectrum is comparable, not the level.

| Signal | Peak dBFS | 0-60 Hz | 60-120 | 120-400 | 400-2k | 2k-8k | 8k+ | Spectral peak |
|---|---|---|---|---|---|---|---|---|
| Hardware clip (whole mix, arp) | 0.0 (raw video level) | -5.1 | -6.1 | -7.9 | -5.5 | -26.9 | -27.0 | 48 Hz |
| Native Boxxx, all layers, `--synth-ladder-rate --synth-osc-pre-filter` (D340) | -9.5 | -4.2 | -3.2 | -9.5 | -15.9 | -32.4 | -26.4 | 37 Hz |
| Native layer A alone (`ns4 render-patch --note 43`, default and with the D340 flags, equal) | -19.3 | -36.9 | -0.9 | -7.3 | -47.2 | -62.5 | -67.2 | 98 Hz |
| **LLE layer A as the ARM leaves it** (`--synth-tap`, host) | **-39.8** (pno2 tap -12.3) | -25.4 | -23.7 | -17.8 | -10.4 | -4.8 | -2.6 | 4.2 kHz |
| LLE layer A, cutoff word injected (s1 row 6) | -56.2 | -0.1 | -24.2 | -21.8 | -24.3 | -39.6 | -58.8 | 5 Hz |
| Oracle ORG, layer A (quoted from [lle-synth-voice-path](lle-synth-voice-path.md) caveats) | -30.6 | | | | | | | |

What matches: the layer gain law and the FX1 scaling (VERIFIED, finding 1), the lane / pan carrier, the record to host level chain order. What does not: the LLE spectrum is broadband (the filter never closes), 20 dB under the native layer in the peak and not a thump; with one cutoff word it becomes low frequency but at an unmatched level because the envelope words are missing too. Native and LLE are therefore **not** comparable in level yet; the hardware thump (41 Hz, [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md) s1 row 2) needs both words.

## 4. What the harness gained

`lle_engine_run --dump-msgs DIR` now also writes `unrouted-CHIP-coreK.msgs` for every `(chip, core)` that has no node (here `unrouted-ORG-core1.msgs`, 13,884 writes in 3,500 ticks). Tooling only; no default, render or digest changes (the engine keeps the writes only when `--dump-msgs` or `--delivery` asked for the message log). Tests: `route::tests::unowned_core_writes_are_kept_only_when_asked`, `report::tests::unrouted_writes_are_split_by_chip_and_core`. `tools/lle_layer_probe.py` builds the program variants, reads the stage levels, checks the layer law and diffs message dumps (6 tests).

## 5. What is still missing and how to measure it

1. **Find the sender of the program cutoff and envelope words.** Run the ARM with `--arm-count` on the layer client sender `0xC01CC85C` and the strip word writer, with an EEPROM program, then with a panel event that selects a program (`PanelEvent` encoder 6 is the Program dial, `nord_lle::panel_seq`; `lle_engine_run` has no flag for panel events yet). Pass criterion: `tools/lle_layer_probe.py diff` between two programs that differ only in cutoff shows non-zero lines in `pno2.msgs` or `org2.msgs`.
2. **Then** rerun the table of s3 with the real words and compare the first 50 ms against the oracle (`synth-e2e-oracle-vs-native` s5) and the hardware kick (41 Hz, -7.8 dBFS held note 43, [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md) 1.1 row 9).
3. ORG core 1 receives 13,884 writes and is not loaded ([lle-engine-run](lle-engine-run.md) "ORG core 1 not loaded"); whether any cutoff word belongs to it can only be seen after item 1, because the dump shows it identical for cutoff 35 Hz and 2,500 Hz.

## 6. Reproduce

```text
# images directory D = a lle_engine_run dir with arm/eeprom.bin (Boxxx, layer B and C off, arp off)
uv run python tools/lle_layer_probe.py variants noarpA.json variants/        # lv100 lv53 lv20 panL panR cut35 cut2500 env0 fltoff
ns4 convert variants/lv53.json --to-ns4p lv53.ns4p                            # then tools/arm_program_load.build_image into D/arm/eeprom.bin
lle_engine_run --dir D --ticks 6000 --runs 1 --note-on 1500:43:100 --note-off 5500:43 \
  --boot-log D/boot_log.jsonl --volume 127 --synth-tap --wav out.wav > lv53.log
uv run python tools/lle_layer_probe.py law lv53.log lv100.log 0.52755904 1.0   # measured vs law ratio
lle_engine_run --dir D --ticks 3500 --runs 1 --boot-log D/boot_log.jsonl --dump-msgs msgs_cut35
uv run python tools/lle_layer_probe.py diff msgs_cut35 msgs_cut2500            # all zero = words not delivered
lle_engine_run ... --dsp-message 1400:2:1:0x28B80BA4:0xDC000000                # inject the cutoff word, 0x28800000 + 4 * 0xE02E9
```

## Implications

- Do not add a layer gain or pan stand-in to the LLE: the gain is the firmware's, there is no layer pan.
- Level and spectrum parity of the Boxxx layer A waits for the program's numeric synth words, not for a mixer.
- The D341 `--synth-tap` caveat "no layer gain" is wrong: the gain is applied after the tap by FX1 (the tap is before the gain, the host after it).

## Follow-ups

- Find what makes the ARM send the cutoff and envelope words (s5 item 1); add a `--panel-event` flag if a dial turn is the trigger.
- Re-measure s3 and the D340 flags against the LLE once the words arrive; then decide the opt-in word stand-in or its removal.
- Cutoff word law for non-Ladder filters (the `0xDC000000` poke is the Ladder24 knob 16 mapping, ASSUMED).
