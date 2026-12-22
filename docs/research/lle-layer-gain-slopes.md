# Piano and sample layer level: LLE slopes against native, and what the unity tap hides

- **Checked:** 2026-12-21 (OS v1.66, factory bank RevK v1.66, release build)
- **Sources (local, never committed):** the images and the golden directory of [lle-smp-census](lle-smp-census.md) s6. Tools: `tools/lle_level_patch.py`, `tools/lle_layer_slopes.py`, `tools/lle_layer_slopes_report.py`, `tools/lle_layer_intervene.py` (all with tests). Data: [lle-layer-slopes.csv](data/lle-layer-slopes.csv) (121 programs, with piano file, Dyn Comp, Unison and Touch; names and numbers only, D20, D128). Read: [piano-layer-law-chain](piano-layer-law-chain.md), [piano-chain-tap-smp](piano-chain-tap-smp.md), [absolute-level-chain](absolute-level-chain.md), [piano-receiver-scale](piano-receiver-scale.md), D343, D369, D395.
- **Question:** the `smp` census reads native minus LLE at a unity-gain lane tap (piano median +7.3 dB, sample -13.0 dB). Where does the firmware apply the layer level, how much of each gap is the tap, and does native get the level or velocity law wrong?

All numbers are EMPIRICAL (one deterministic run per variant) unless tagged.

## 1. Answer

| Question | Result |
|---|---|
| Where the layer level is applied | After the lane tap. The lane does not move with the program's layer level (slope 0.000 on 121 of 121). The host does (slope 1.000 against `(v/127)^2`) on the 108 programs without Reverb GLOBAL. Piano: FX core 1 rows ([piano-layer-law-chain](piano-layer-law-chain.md) s1, VERIFIED there) |
| Level law | Native matches: slope 1.000 (min 0.992) |
| Piano velocity law | Native matches in the median at Dyn Comp 0 (0.001 dB per step, 55 programs, with outliers, s4); it flattens with Dyn Comp 1 and 2, the LLE does not (s5) |
| Sample velocity law | Not measurable: the sample stand-in sends velocity 100 (LLE slope 0 at every velocity) |
| Piano gap | Tap: median -0.3 dB (chain) plus the program's layer level (median 0, down to -10.6 dB). Native against LLE codec: median +8 dB |
| Sample gap | Tap: -11.3 dB. Stand-in sound: -10.7 dB. Native against LLE codec, same sound: +9.6 dB (medians per part, so they do not sum exactly) |

The remaining +8 to +10 dB is **not** shown to be a native gain error. It is a level offset between two chains whose receiver and ring scales are ASSUMED on the LLE side; slopes cannot see it. No level changes.

## 2. Method

Per program, one layer isolated (the others at level 0), `ns4 render-patch` note 60 against `lle_golden` (`smp-key` for piano with the program's own `.npno`, `sy-key` for sample), held-window RMS. The tool rejects a program with only piano B enabled (`smp-key` binds and taps layer A) and a `--sample` other than the stand-in (`native_si` names it); neither case occurs in the published run.

| Variant | Change |
|---|---|
| `stored` | program as shipped |
| `L127 L90 L64 L40` | isolated layer at that level, velocity 100 |
| `V40 V70 V127` | level 127 |
| `fxoff` | level 127, the layer's FX block off |
| `native_si` | sample programs: native render with the stand-in sample's id |

`resid_iso = native - (LLE host + 6.02 dB)` at level 127 (DAC word = `fix(clip(2x))`, [piano-receiver-scale](piano-receiver-scale.md) s1, VERIFIED there).

## 3. The tap, stage by stage

`gap_census = tap_part + rest`, `tap_part = (host + 6.02) - lane`, `rest = native - (host + 6.02)`. Piano, Reverb GLOBAL off (85 programs):

| Stage between tap and codec | Median dB | Range |
|---|---:|---|
| the program's own layer level `(v/127)^2` | 0.0 | -10.6 to 0 |
| copy of the layer through the other piano fader | +6.0 | 0 to +9.1 |
| the rest of the chain (master 127, DMA words, DAC x2) | -0.27 | -0.57 to +0.08 |

- **The copy is a harness artefact and only touches the host reading.** `write_smp_tdm_frames` (tagged ASSUMED) puts four chronological tap samples into the four slots of a pass, so piano B's bus gets a copy of layer A and layer B's stored level (even when B is off) scales it. Astoria: host ratio 64/127 is 0.458 as shipped and 0.2540 with B at 0 (law 0.2540). The firmware's second slot stays 0 when only A plays ([piano-chain-tap-smp](piano-chain-tap-smp.md)). Follow-up 1.
- That `chain_db` is this narrow over 85 programs is the check that the three rows account for `tap_part`.
- Sample (23 programs): chain -10.32 dB (the FX1 gain 0.1513 and the DAC staging, D343, D369), layer level median -1.0 dB, no copy.
- **FX sends and FX blocks:** `resid_fxoff` median +9.27 against `resid_iso` +7.98, so the programs' own FX blocks hide about 1.3 dB of the difference.
- **Reverb GLOBAL (13 programs):** host slope 0. The FX words keep their boot value in these two scenarios, so the LLE run never applies the layer level. Their host numbers are excluded from the tables.

## 4. Velocity

| Piano, GLOBAL off | Lane | Host | Native |
|---|---:|---:|---:|
| Median slope, dB per velocity step | 0.201 | 0.199 | 0.181 |

Median per-program difference native minus lane: -0.009. By Dyn Comp value (CSV column `dyn_comp`): 0: +0.001 (n=55), 1: -0.057 (26), 2: -0.111 (4). The medians hide a spread: at Dyn Comp 0, 28 of the 55 programs differ by more than 0.02 dB per step (largest French Harpsi +0.18, Roto EP Ondre J +0.16, Long EP Ondre J -0.16, Bubbles Mk I and Snappy D6 0.11). Those are not explained.

## 5. Causes, tested by changing one field

`tools/lle_layer_intervene.py` changes one field of one program and reruns (piano A isolated, FX off).

| Intervention | LLE lane slope | Native slope | Reading |
|---|---|---|---|
| Astoria, Dyn Comp 0 / 1 / 2 / 3 | 0.231 at all four | 0.227 / 0.153 / 0.094 / 0.054 | only native reacts |
| Felt Clouds (Bank E), Dyn Comp 2 (own) and 0 | 0.216 at both | 0.094 and 0.217 | native at 0 matches the LLE |
| Astoria, KB Touch 0 / 1 / 2 (positive control) | 0.231 / 0.219 / 0.205 | 0.227 / 0.210 / 0.194 | the program recall reaches the key handler |

So on the LLE, Dyn Comp does nothing to lane or host in the two programs where it was changed (Astoria 0 to 3, Felt Clouds 2 and 0). The wider sweep is co-variation only. This is evidence about the LLE only: no ARM edit word for Dyn Comp has been identified ([OQ73](../OPEN-QUESTIONS.md)), and the manual says the hardware has the function. D450 makes the LLE behaviour an opt-in; the default is unchanged.

**Unison.** Astoria, Unison 1: LLE lane L/R correlation goes from 0.64 to -0.44, native stays 0.61. The census compares a mono mix, so the LLE lane reads 6.9 dB lower (native 0.2 dB), of which only 2.6 dB is channel power. Unison outliers (`resid` 8.0 to 14.6 here) are therefore mostly the metric.

## 6. Spread of the piano residual

Piano, GLOBAL off (85 programs): `resid_iso` sd 3.7 dB (`resid_fxoff` 2.7). The piano file explains 59 % (`iso`) and 87 % (`fxoff`) of the variance over 26 files. That is co-variation, so sounds were swapped into Astoria (own residual 8.0). The swaps run with FX off, so both residual columns are `resid_fxoff`:

| Sound swapped in | Residual | Its own programs | Reading |
|---|---:|---:|---|
| French Harpsichord | -2.5 | -1.5 | follows the file |
| Marimba | 2.7 | 2.8 | follows the file |
| Clavinet D6 | 2.4 | 4.3 (median of 6) | mostly the file |
| White Grand | 8.5 | 8.5 | follows the file |
| EGrand | 8.7 | 13.6 (Live CP Grand), 17.1 (Unstable CP) | not the file: Unison (s5), and Dyn Comp for Unstable CP |

The French Harpsichord swap also flattens the LLE velocity slope (0.231 to 0.057) while native stays at 0.251; its own program shows the same (lane 0.053, native 0.232). One sound, not explained: follow-up 3. EP1 Deep Timbre swapped in reads 8.5 against 13.7 for Soft Mk I, unexplained. Sample residual outliers (OD Rock Bass +16, Dynamic Trumpet -11) compare different sounds (`resid` uses the program's own sample against the stand-in).

## 7. Reproduce

```bash
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
uv run python tools/lle_layer_slopes.py run --work W --images target/golden --backup "$BK" --bin target/release \
  --sample target/golden/arm/sample.nsmp4 --causes docs/research/data/lle-silent-causes.csv --only piano,scenario --jobs 4
uv run python tools/lle_layer_slopes_report.py --work W --out docs/research/data/lle-layer-slopes.csv
uv run python tools/lle_layer_intervene.py --work I --images target/golden --backup "$BK" --bin target/release \
  --program "Program/Bank A/Astoria Grand.ns4p" --dyn-comp 1 --dyn-comp 2 --dyn-comp 3 --touch 1 --touch 2 --unison 1
uv run python tools/lle_layer_intervene.py --work I --images target/golden --backup "$BK" --bin target/release \
  --program "Program/Bank E/Felt Clouds.ns4p" --dyn-comp 0
```

The swaps use `--sound "Piano/.../<name>.npno"` (the backup entry name). The images are built as in [lle-smp-census](lle-smp-census.md) s6. Three rows of this run differ from [lle-smp-census.csv](data/lle-smp-census.csv) by more than 0.15 dB (Spin EP Whl -1.0, Roto EP Ondre J -0.55, Spin Wurly II -4.6); cause not checked.

## Implications

- A level gap at the lane tap is not a gain error: the lane has no layer level and, for sample, sits 10.3 dB above the codec.
- Layer level and piano velocity laws need no change. Dyn Comp is the one law where native and LLE disagree.
- Absolute level stays open (OQ20). This sweep does not add evidence for a native gain change.

## Follow-ups

1. Put the SMP tap samples in the slots the firmware uses (`write_smp_tdm_frames`), then rerun the sweep: host loses the copy.
2. Find the Dyn Comp edit word in the ARM (OQ73, bean ns4-pn7u).
3. French Harpsichord velocity slope; EP1 Soft Mk I; the three census rows above.
4. Apply the program level under Reverb GLOBAL in the `smp-key` / `sy-key` runs.
5. Compare channel power, not a mono mix, in the census.
