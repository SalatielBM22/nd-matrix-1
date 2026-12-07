# Host-scale taps per engine: what the layer level does to the chain taps (bean ns4-7d2q)

- **Checked:** 2026-12-07
- **Sources (local, never committed):** the 384-program chain census and native renders of [chain-tap-census](chain-tap-census.md) (`chain.jsonl`, `expect.jsonl`, `wav/`), `tools/census_level_law.py` (new, 6 tests), `docs/research/synth-layer-level-law.md`, `smp-bus-tap.md`, `arm-dsp-live-link-synth.md`.
- **Question:** can the PNO core 2, SMP and SY taps be put on the host scale of the PNO core 1 lane by applying the program's layer level (the post layer gain word, before FX), and is the held-window median gap then within a 6 dB spread? (causes 1, 3, 6, 7, 10 of the census)

Tags: **EMPIRICAL** (one run per program, key 60 velocity 100, the census inputs; no new live run).

## 1. Short answer

**No tap became host scale in this session.** The layer level (firmware word `(v / 127)^2`, VERIFIED D87, times the key zone gain) applied to the existing taps does not make any of them host scale: PNO core 2 and SY stay at SD 7 to 11 dB and corr 0.0 to 0.2; only the SMP ring improves a little (SD 4.3 to 4.1 dB, corr 0.4 to 0.5, still under 0.7). So the missing scale is not the layer gain alone. The harness gained an opt-in `--bus-layers` run (SMP layer bus taps, `tools/smp_bus_levels.py`); its census has not been run in full.

Gap = tap peak in DAC terms (`x + 6.02 dB`) minus the native peak in the held window 0.0875 to 0.2375 s. "Corr" is the correlation of the tap (law applied) with the native held peak, both in dB. Host scale needs SD < 6 dB **and** corr >= 0.7 (a saturated tap has a small spread and no level).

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
| (a) SY ring | **Not saturation: a stalled voice.** Live run of Hybrid Str Whl (key 60, 1,500 ticks, `--return-path`, 2026-12-07): voice 0 reaches the playing state `0x1C0851` at tick 901 and stays, 1,627 audible ticks, ring peak 0.05394, RMS 0.0430 (a flat level, not a waveform), but the step word `DM(0x9242D)` stays 0 and `source_frames` is 0.0, so the voice re-reads one source frame. 77 of the 98 nonzero SY peaks carry the same 0.053942 | the tap holds a DC value of the stalled voice, the same in every program: no program level, no sample level. A pre-clamp word would read the same DC | the writer of the pitch table entry `e` (OQ22, [sy-pitch-entry-writer](sy-pitch-entry-writer.md): 0 writes found, the ARM fills it on hardware; the `sy-pitch-e` work); until the step word is nonzero no SY tap can be host scale. [sy-live-chip](sy-live-chip.md) s4 recorded the same 0 step word for Choir. Not done |
| (b) PNO core 2 after the layer gain | the voice window `0xC1F89` is the synth voice record; the layer gain lives in the FX core (rows 17..19, `synth-layer-level-law.md` s3), not in PNO core 2, and the FX unit is not a live chip in the harness. The layer word applied offline (above) does not help: SD 10 to 11 dB, corr 0.2, also for the 48 single layer, no arp programs (SD 10.4) | the 10 dB spread is not the layer level: amp envelope shape, velocity and filter state between the voice record and the output, plus the three synth layers sharing one record | a live FX core 1 chip behind PNO core 2 (`sharc-fxlive` exists; the FX chain is the work of `lle-fx-chain`, PR #808, not touched here) and a tap on its post-gain bus |
| (c) SMP with the program level | the ring is layer A before the chain and only the first ~2,300 frames (53 ms, `smp-bus-tap.md` s4); with the layer A level law the SD drops a little (4.3 to 4.1) and the correlation rises from 0.4 to 0.5, still under 0.7 | the program level is not what separates the programs; the native side has the piano timbre chain and velocity | the SMP bus tap over the whole note (`--bus-tap`; today one run per program and layer) |
| (d) layer B and mixed engines | not measured here: layer B needs one run per bus address (`rec[-18]`, `smp-bus-tap.md` s5) and the mixed programs a common post gain bus | | a harness change in `program_rank_chain.py` to run the `B` bus tap per layer; hours of CPU per census (about 3 min per piano program) |

Other beans: the 7 SAMPLE programs with a silent SY ring (`ns4-ciwx`) and the 5 wavetable programs at +14 dBFS (`ns4-8lfz`) are unchanged by this note: no new tap exists to report on them.

## 3. What this does not claim

The conclusion is about the layer level law only. It does not say a host-scale tap for synth or sample is impossible: the FX input bus is the expected place and was not read. The native side is the checkout default render (not `--firmware-all`). One note, one velocity. The thresholds (SD 6 dB, corr 0.7) are conventions of the tool (ASSUMED).

## Implications and follow-ups

- Do not spend a census rerun on layer-level taps: the offline test shows they cannot reach host scale.
- Next real step, one session each: (1) SY: first a nonzero step word (pitch entry `e`, OQ22, sy-pitch-e), then a post-gain tap; a pre-clamp tap alone is moot; (2) run `sharc-fxlive` behind PNO core 2 and read the post-gain bus, or take the layer rows 17..19 of FX core 1 at the hand-over; (3) SMP bus tap for layer A and B in `program_rank_chain.py`.
- Bean `ns4-7d2q` stays open with this note as its first result; [OQ24](../OPEN-QUESTIONS.md) is unchanged.

## Reproduce

```bash
PYTHONPATH=tools python tools/census_level_law.py --chain chain/chain.jsonl --expect expect.jsonl --wav-dir wav
# inputs as in chain-tap-census.md (Reproduce)
```
