# Chain tap census of the 384 programs, rerun on current main (2026-12-07)

- **Checked:** 2026-12-07
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, OS v1.66 `target/fw_unpacked`, `target/PNO/core{1,2}_sram.bin`, `target/oracle/{sy,smp}.bin`; `tools/program_rank_chain.py` (live ARM + SHARC, pace 1 default, key 60 velocity 100, 1,500 ticks held, 3,000 with the SMP chip, 15,000 for arp programs, `--audio-for` the 113 SAMPLE programs), `tools/program_expect.py`, `ns4 render-patch ENTRY --note 60 --velocity 100 --frames 24000 --hold 12000` (checkout defaults: Vox default D292, B3 stage opt-in, percussion words), `tools/census_tap_gap.py` (new, with tests). Data: [chain-tap-census.csv](data/chain-tap-census.csv) (numbers only).
- **Question:** ([audio-remaining](audio-remaining.md) row 24) which of the 384 programs are silent, clipped or far from the LLE under the `tools/compare_core_lle.py` convention (mono, held window 0.0875 to 0.2375 s, DAC = host x + 6.02 dB), and what are the top causes?

Tags: **EMPIRICAL** (one run, one note, harness numbers).

## 1. Short answer

| Result | Value |
|---|---|
| Programs with a native render and a chain record | 384 of 384 (0 failed harness runs) |
| Native silent at key 60 (0.25 s hold) | 1: Bank F/5th Poly Arp (arp program, first step after the hold) |
| Native clipped (peak >= 0.99) | 0 (peak range -56.4 to -3.3 dBFS, median -16.5) |
| Chain tap silent although the program expectation (`program_expect.py`) marks the engine audible (not a measured firmware output) | 7, all SAMPLE programs (SY ring 0): Oo Pad Whl, Hangar Choir, Pillow Fight, Helium Whl, Bell Strings, Glass Pad, Unclocked Pad |
| No tap at all for an engine the expectation marks audible | 0 |
| Chain clipped (PNO core 1 lane word >= 0.5) | 0 of the 26 programs whose selected tap is PNO core 1; the other 7 organ-containing programs select another tap and are not checked |
| "Far" (more than 6 dB from the median offset of its tap kind) | 137 of 384, but see s2: **most of this is the tap's own scale, not an engine defect** |

**The census cannot give a level verdict for 5 of the 6 tap kinds.** Gap = tap peak (DAC terms) minus the native peak inside the held window 0.0875 to 0.2375 s after the first sound (clipping uses the whole-render peak). Median gap and correlation of tap with native held peak per tap kind:

| Tap | Programs | Median gap dB | Range dB | Corr with native held peak | Reading |
|---|---|---|---|---|---|
| PNO core 1 lane (organ) | 26 | +2.1 | -15.2 .. +7.6 | 0.71 | host-scale word, the only tap with a usable level |
| SMP ring (piano layer A) | 108 | -3.9 | -15.0 .. +10.1 | 0.40 | layer A before the chain; no program level |
| SY ring (SAMPLE) | 83 | +3.7 | -6.3 .. +24.9 | 0.22 | 64 of 83 read exactly -19.3 dBFS (saturated) |
| PNO core 2 voice window (synth) | 159 | +16.7 | -3.7 .. +46.2 | 0.22 | voice record before layer gain and FX |

## 2. Ranking

Full ranked list: the CSV (hard flags first, then by absolute residual after removing the median of the tap kind). The 20 worst by this ranking are almost all tap-scale artefacts (causes 1, 3 and 6; cause 4 is unresolved); the rows that carry information are in the cause table.

## 3. Top 10 causes

| # | Cause | Programs | Example (numbers) | Kind |
|---|---|---|---|---|
| 1 | **SY ring tap saturates at -19.3 dBFS**: no level information | 64 of 83 SAMPLE | Hybrid Str Whl, Acoustic Guitar: tap -19.3, native -19.8 / -15.0 | tap |
| 2 | **SAMPLE voice starts but the SY ring stays 0** (`go` 1 to 2, voice 0 playing at tick ~903, `audio_ticks` 0) | 7 | Oo Pad Whl: native held peak -32.0 dBFS, tap silent | **answered ([sample-sy-slots](sample-sy-slots.md), D301): 6 of the 7 are a tap gap** (the voice writes frame word 2 or 4 for layer B or C, the tap reads layer A); Unclocked Pad has no voice within 16,200 ticks (layer B arp at 16 bpm); firmware output was not measured at the DAC |
| 3 | **PNO core 2 window is the voice record before layer gain / FX**: tap does not follow level | 159 synth taps | ScissorSplit Whl tap -7.5, native held peak -53.7; Glow Chords Whl -14.1 / -57.8 | tap |
| 4 | **Wavetable / SUPER words above unity (+14.2 .. +14.9 dBFS)** | 5 (4 synth, 1 with piano) | Dance Lead +14.9, Gravity Whl +14.9, Super Org Punch +14.7, Scream Lead AT +14.2, Shiny Synth Keys +14.9 | **unresolved**: these 5 stand out of the window (the rest stay under +4), but whether the words are really over unity or the window sees pre-scale words is the open question of the follow-up; no program is judged wrong |
| 5 | **Arp programs: native held window misses the first step** (chain holds 15,000 ticks, the native render 0.25 s) | 31 arp programs; native silent 1 | 5th Poly Arp: native -240 dBFS, tap -3.0; ZigZag Arp J3 native held peak -49.8 | native harness |
| 6 | **Piano + synth programs: the tap picked is the synth window, the piano layer is not in the number** | 41 | Cinematic Grand resid -21.1 (tap -16.2, native -11.2); Marimba Pad Whl -20.3 | tap |
| 7 | **SMP tap (layer A, no program level) against native with the program level**: sign flips with the program's piano level | 108 | Dyno Stone Mk I tap -23.7 / native held -8.7 (resid -11.1); J3 Electric Pno -16.5 / -26.6 (+14.0); French Harpsi -34.5 / -40.4 (+9.7) | tap / native level |
| 8 | **Organ lane far below native**: organ level `K`, Leslie / amp absent in the lane (audio-remaining row 3) | 5 of the 26 PNO 1 taps beyond 6 dB | Windhoek B3 II lane -19.7 / native -4.5 (-17.3); B3 Shade -7.7 | native or LLE (open, row 3) |
| 9 | **Native very quiet** (whole-render peak below -35 dBFS: 19 programs including the silent 5th Poly Arp, 18 without it; below -40: 12) | 18 | Glow Chords Whl -56.4, ScissorSplit Whl -50.4, J3 80 Underscore -48.6, Heart Strings II -42.0 | native, unverified (gain staging, closed filter, arp) |
| 10 | **Layer B and mixed engines have no tap of their own** (33 two-layer piano programs, D216 / D235) | 33 | Simple Tune: ranked through the bus tap only | coverage |

Causes 1, 3 and 6 are about the measuring point, not the engines: no program can be called wrong by them. Causes 2, 5, 8 and 9 are real candidates; cause 4 is unresolved (see its row).

## 4. Quick wiring fixes

None found. Every cause needs either a new tap (host-scale word per engine) or an LLE change; none is a one-line wiring error. Native defaults are untouched.

## 5. What this does not claim

One note (60), velocity 100, one run per program, harness load varied (other sessions on the machine). The native side is the checkout defaults with no firmware flags (the native rows are the product path, not `--firmware-all`). "Far" uses a convention (6 dB, ASSUMED). No hardware recording.

## Implications and follow-ups

Follow-up briefs (committed): [chain-tap-census-followups](chain-tap-census-followups.md), one bean each: `ns4-7d2q` host-scale taps (causes 1, 3, 6, 7, 10), `ns4-ciwx` SAMPLE ring silence (2), `ns4-8lfz` wavetable scale (4), `ns4-vxq7` arp hold and quiet native programs (5, 9).

## Reproduce

```bash
python tools/program_expect.py --programs factory_programs/Program --ns4 ns4 --key 60 --out expect.jsonl
# native renders: ns4 render-patch "<entry>" --backup <ns4b> --note 60 --velocity 100 --frames 24000 --hold 12000 --wav wav/<Bank>__<Name>.wav   # spaces in the bank and the name become underscores: Bank_A__12dB_Sweep.wav
# chain: tools/program_rank_chain.py as in program-ranking.md (Reproduce), plus --smp, --expect, --audio-for
python tools/census_tap_gap.py --chain chain/chain.jsonl --expect expect.jsonl --wav-dir wav --csv docs/research/data/chain-tap-census.csv
```
