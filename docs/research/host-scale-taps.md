# Host-scale taps per engine: what the layer level does to the chain taps (bean ns4-7d2q)

- **Checked:** 2026-12-07
- **Sources (local, never committed):** the 384-program chain census and native renders of [chain-tap-census](chain-tap-census.md) (`chain.jsonl`, `expect.jsonl`, `wav/`), `tools/census_level_law.py` (new, 6 tests), `docs/research/synth-layer-level-law.md`, `smp-bus-tap.md`, `arm-dsp-live-link-synth.md`.
- **Question:** can the PNO core 2, SMP and SY taps be put on the host scale of the PNO core 1 lane by applying the program's layer level (the post layer gain word, before FX), and is the held-window median gap then within a 6 dB spread? (causes 1, 3, 6, 7, 10 of the census)

Tags: **EMPIRICAL** (one run per program, key 60 velocity 100, the census inputs; no new live run).

## 1. Short answer

**No tap became host scale in this session.** The layer level (firmware word `(v / 127)^2`, VERIFIED D87, times the key zone gain) applied to the existing taps does not make any of them host scale: PNO core 2 and SY stay at SD 7 to 11 dB and corr 0.0 to 0.2; only the SMP ring improves a little (SD 4.3 to 4.1 dB, corr 0.4 to 0.5, still under 0.7). So the missing scale is not the layer gain alone. The harness gained an opt-in `--bus-layers` run (SMP layer bus taps, `tools/smp_bus_levels.py`); its census has not been run in full.

Gap = tap peak in DAC terms (`x + 6.02 dB`; **exception: the SMP ring peak is compared as read, in ring scale, without the offset**) minus the native peak in the held window 0.0875 to 0.2375 s. "Corr" is the correlation of the tap (law applied) with the native held peak, both in dB. Host scale needs SD < 6 dB **and** corr >= 0.7 (a saturated tap has a small spread and no level).

| Tap | Law | n | Median gap dB | SD dB | 5 % .. 95 % dB | Corr | Host scale |
|---|---|---|---|---|---|---|---|
| PNO core 1 lane (organ) | none | 26 | +2.1 | 4.9 | -12.2 .. +7.1 | 0.7 | yes (the reference) |
| PNO core 2 voice window | none | 159 | +16.7 | 10.2 | +3.7 .. +38.3 | 0.2 | no |
| PNO core 2 voice window | x layer level | 159 | +17.6 | 10.7 | +2.0 .. +39.4 | 0.2 | no |
| PNO core 2 voice window | x level^2 | 159 | +14.2 | 11.3 | -2.9 .. +38.3 | 0.2 | no |
| SMP ring (layer A) | none | 108 | -3.9 | 4.3 | -11.0 .. +4.3 | 0.4 | no |
| SMP ring | x level (layer A) | 108 | -4.5 | 4.1 | -11.1 .. +2.5 | 0.5 | no |
| SMP ring | x level^2 (layer A) | 108 | -4.8 | 4.1 | -11.5 .. +1.5 | 0.5 | no |
| SY ring | none | 83 | +3.7 | 5.7 | -5.6 .. +14.8 | 0.2 | no |
| SY ring | x level, x level^2 | 83 | +6.5 / +4.0 | 7.1 / 7.0 | -5.0 .. +20.0 | 0.0 | no |

Only programs with a held native window and a sounding tap count. Layers: scene I, key zone gain > 0 and level > 0 (`program_expect.py`).

## 2. Per tap

| Tap | Finding | Why it is not host scale | What it needs |
|---|---|---|---|
| (a) SY ring | **Not saturation: a stalled voice.** Live run of Hybrid Str Whl (key 60, 1,500 ticks, `--return-path`, 2026-12-07): voice 0 reaches the playing state `0x1C0851` at tick 901 and stays, 1,627 audible ticks, ring peak 0.05394, RMS 0.0430 (a flat level, not a waveform), but the step word `DM(0x9242D)` stays 0 and `source_frames` is 0.0, so the voice re-reads one source frame. 77 of the 98 nonzero SY peaks carry the same 0.053942 (observed programs only; the step word was read live in one program, Hybrid Str Whl, and the 77 equal peaks are the evidence for the rest, ASSUMED) | in the 77 observed programs the tap holds the same DC value of the stalled voice (the other 21 nonzero peaks differ and are not explained here): no program level, no sample level seen. A pre-clamp word would probably read the same DC (ASSUMED, not measured) | the writer of the pitch table entry `e` (OQ22, [sy-pitch-entry-writer](sy-pitch-entry-writer.md): 0 writes found, the ARM fills it on hardware; the `sy-pitch-e` work); until the step word is nonzero no SY tap can be host scale. [sy-live-chip](sy-live-chip.md) s4 recorded the same 0 step word for Choir. Not done |
| (b) PNO core 2 after the layer gain | the voice window `0xC1F89` is the synth voice record; the layer gain lives in the FX core (rows 17..19, `synth-layer-level-law.md` s3), not in PNO core 2, and the FX unit is not a live chip in the harness. The layer word applied offline (above) does not help: SD 10 to 11 dB, corr 0.2, also for the 48 single layer, no arp programs (SD 10.4) | the 10 dB spread is not the layer level: amp envelope shape, velocity and filter state between the voice record and the output, plus the three synth layers sharing one record | a live FX core 1 chip behind PNO core 2 (`sharc-fxlive` exists; the FX chain is the work of `lle-fx-chain`, PR #808, not touched here) and a tap on its post-gain bus |
| (c) SMP with the program level | the ring is layer A before the chain and only the first ~2,300 frames (53 ms, `smp-bus-tap.md` s4); with the layer A level law the SD drops a little (4.3 to 4.1) and the correlation rises from 0.4 to 0.5, still under 0.7 | the program level is not what separates the programs; the native side has the piano timbre chain and velocity | the SMP bus tap over the whole note (`--bus-tap`; today one run per program and layer) |
| (d) layer B and mixed engines | not measured here: layer B needs one run per bus address (`rec[-18]`, `smp-bus-tap.md` s5) and the mixed programs a common post gain bus | | a harness change in `program_rank_chain.py` to run the `B` bus tap per layer; hours of CPU per census (about 3 min per piano program) |

Other beans: the 7 SAMPLE programs with a silent SY ring (`ns4-ciwx`) and the 5 wavetable programs at +14 dBFS (`ns4-8lfz`) are unchanged by this note: no new tap exists to report on them.

## 2b. SMP layer bus tap pilot (opt-in `--bus-layers`, 2026-12-07)

New: `program_rank_chain.py --bus-layers` adds one live run per program with the layer bus tap (`--bus-tap ADDR --bus-side`, held 6,500 ticks) and stores `bus` = `tools/smp_bus_levels.py` levels (mono, onset, held window 0.0875 to 0.2375 s). Default census unchanged. Tests: `test_smp_bus_levels.py` (5), `test_program_rank_chain.py` (2 new).

Pilot: 12 piano programs with layer A (7 single layer, 5 two layer), run with 3,000 ticks (5,968 frames, held window cut at 0.137 s); two programs repeated with 6,500 ticks (12,298 frames, full window): RMS within 1 dB of the short run. The pilot windows were partial (the held window ended at 0.137 s, not 0.2375 s); `bus_levels` now returns no held fields unless the capture covers the full window, so a rerun at 6,500 ticks is required for a clean table. Gap = tap minus native held level, in the ring scale (no DAC offset; the SMP ring itself is ring scale, not DAC, and the census compared it unshifted: ASSUMED) and with the DAC convention (+6.02 dB, `x` to DAC):

| Tap | n | Median gap dB | SD dB | Min .. max |
|---|---|---|---|---|
| ring peak (layer A, existing) | 12 | -4.6 | 2.0 | -8.3 .. -1.7 |
| bus peak (layer A) | 12 | -6.5 | 2.7 | -9.8 .. -0.8 |
| bus RMS (layer A) | 12 | -6.3 (**-0.3 with +6.02 DAC**) | 2.8 | -10.5 .. -2.3 |
| bus RMS x level^2 | 12 | -7.7 | 3.7 | -15.9 .. -2.6 |

Reading (EMPIRICAL, n = 12, levels 0.88 to 1.0 in most): the layer A bus is no tighter than the ring and is not improved by the program level (the 12 are near full level, so this is weak evidence for the law); its median offset to the native render is about 6 dB, which the DAC convention (`+6.02 dB`) takes to -0.3 dB. So the SMP bus is plausibly the host word of layer A before the FX; the SD of 2.8 dB is under 6 dB, but 12 programs cannot give a correlation or a verdict. **Layer B: not measurable.** The bus `0x9405A` is silent on all 5 two-layer programs: `arm_piano_bind.active_layer` binds one piano layer (the first enabled), so layer B of an A+B program never plays. `piano_layers` therefore runs only the bound layer (A, else B). The two-layer bind probe exists (section 2c: both layers bind and send descriptors), but the single-image flash blocks a layer B measurement.

Next: run `--bus-layers` over the 152 layer A programs (about 6 min per program with the census run, 8 workers, about 2 h) and read the spread and correlation. `census_tap_gap.py` does not read `rec["bus"]` yet (it reads the ring taps only): the bus levels sit in `chain.jsonl` under `bus` and need a reader before the verdict can be tabulated. Then layer B for (d) after `ns4-veju`.

## 2c. Two-layer bind probe (opt-in `--piano-bind-b`, 2026-12-07)

`arm_dsp_live.py --piano-bind-b` binds piano layer B (core 2, entry 2) next to layer A (core 0, entry 1) with the real loader (`arm_piano_bind.bind_pianos`) and watches layer B's stroke descriptors with a passive feed (`NullLink`, nothing placed). Piano Room (Bank B, A = Bambino Upright Med, B = Amber Upright XL), key 60, 3,000 ticks:

| Check | Result | Tag |
|---|---|---|
| Both layers bound | status 0 / 0, pool objects on core 0 and core 2 | EMPIRICAL (1 program) |
| SMP key messages in the key phase | 994 (about 495 with layer A only in the census) | EMPIRICAL |
| Layer A descriptors | 3, `law_ok` 3 | EMPIRICAL |
| Layer B descriptors (frame counts of the B file's strokes 586, 577, 593) | 3, `law_ok` 3 | EMPIRICAL |
| `rec[-11]` (directory index) of A and of B | **both 28271** | EMPIRICAL |
| Lookup record word 2 set to `1000 * entry` | `rec[-11]` unchanged (28271): not the source | EMPIRICAL (1 run) |

Reading: the ARM side is ready (the firmware starts layer B voices and sends descriptors for the B file). What blocks a layer B bus tap is the flash: `sharc-live` holds one image with one base (`SmpFlash`, `F REC11`), and both layers ask for directory index 28271, so one flash cannot serve two different files. Two changes are needed, neither done: (1) a distinct directory index per sound (see the paragraph below: it is not an input of the stub), (2) a multi-image `SmpFlash` (`L` per file, `F REC11 SLOT`) in `crates/nord-sharc`. Until then layer B voices read layer A's file and the layer B bus carries garbage; the census therefore still runs the bound layer only (`piano_layers`).

**Where 28271 comes from (searched, not found).** Rejected by runs (Piano Room, `--piano-bind-b`, rec11 of A and B stayed 28271): word 2 of the lookup record (`1000 * entry`), all three spare words of the lookup record (`1000 * entry` each), header bytes 10 and 11 of the device image (B set to 32367). Rejected by search: no stroke record of the two `.npno` files holds it (the big-endian halfword `0x6E6F` is only in the file header at `0x0A`, outside the stroke table `0x756`); the firmware image holds it as 12 aligned words, all inside text strings (no code constant, no `movw`). A memory scan after both loads finds 40 words equal to 28271 in the heap (`0x90C03D44 ..`, `0x90C32AEC ..`, a dense array): state the ARM has before any sound is loaded; the exact LLE with the real library reads the same value (`a52-library-bind.md`). Reading (ASSUMED): `rec[-11]` is the directory index from the ARM's own flash file system tables, which the stub harness leaves in their reset state, so every sound gets one value. The route to a per-sound index is the FFS mount of D298 (`crates/nord-lle/tests/ffs_mount_smp.rs`, merged PR 874) in the exact LLE, not the Python stub library.

**FFS mount route checked (2026-12-07): not usable yet.** [ffs-mount](ffs-mount.md) s4 and bean `ns4-veju` (open): with the mount the firmware's list and select are reached, but the load op `0xC00C0444` is not called (empty pool at `[core + 0x14]`), so no (page, position) pair reaches the SMP and not even layer A plays in the exact LLE. Layer B bus levels therefore wait for `ns4-veju` (firmware-driven piano load), after which each mounted file has its own directory index from the file system.

## 3. What this does not claim

The conclusion is about the layer level law only. It does not say a host-scale tap for synth or sample is impossible: the FX input bus is the expected place and was not read. The native side is the checkout default render (not `--firmware-all`). One note, one velocity. The thresholds (SD 6 dB, corr 0.7) are conventions of the tool (ASSUMED).

## Implications and follow-ups

- Do not spend a census rerun on layer-level taps: the offline test shows they cannot reach host scale.
- Next real step, one session each (SMP part: section 2b): (1) SY: first a nonzero step word (pitch entry `e`, OQ22, sy-pitch-e), then a post-gain tap; a pre-clamp tap alone is moot; (2) run `sharc-fxlive` behind PNO core 2 and read the post-gain bus, or take the layer rows 17..19 of FX core 1 at the hand-over; (3) SMP bus tap for layer A and B in `program_rank_chain.py`.
- Bean `ns4-7d2q` stays open with this note as its first result; [OQ24](../OPEN-QUESTIONS.md) is unchanged.

## Reproduce

```bash
PYTHONPATH=tools python tools/census_level_law.py --chain chain/chain.jsonl --expect expect.jsonl --wav-dir wav
# inputs as in chain-tap-census.md (Reproduce)
```
