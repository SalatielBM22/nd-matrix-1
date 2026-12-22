# B3 percussion: the processor's path response

**Checked:** 2026-12-22
**Sources (local, never committed):** PNO core 1 rows of the B3 processor `0x121E2B` from the OS v1.66 update file (`NS4_WAVE_TABLES`), run bit exactly on the firmware machine.
**Question:** is the percussion key weight `DM 0x95241 + (n - 24)` enough for the native partial, or does the processor treat the percussion window differently from a drawbar window?

## 1. Answer

| Item | Result | Tag |
|---|---|---|
| Path | The percussion window does not add like a drawbar window. At the same weight and ring word its line is `R(k)` times the drawbar line: `R` = 0.25 at ring word 0, 4.27 at 36, 4.44 at 78 | VERIFIED (run, [b3-perc-response.csv](data/b3-perc-response.csv)) |
| Dependence | `R` depends on the ring word only (the same from 2nd and 3rd harmonic keys); linear for weights up to 0.08, saturating above; independent of the gain word `G` | VERIFIED (test `the_probe_weight_is_in_the_linear_range`, runs) |
| Dry gain `0xB44C0` | Does not reach the partial | VERIFIED (D465) |
| Ring amplitude | The percussion item writes the wheel after the drawbar item, which lowers its amplitude (`T[note][1] / T[note][0]`, note 72: 0.2945 for 0.3704) | VERIFIED ([b3-generator](b3-generator.md)) |
| Level words | Over normal slow: fast 1.450, soft 0.3337, soft fast 0.4838 | VERIFIED (D465) |

So with `--b3-percussion-weights on` the native partial is `W_perc(key, harmonic) x R(k) x A'(k)` times the level words and the envelope, added outside the dry dip.

## 2. Against the bit exact stage

Percussion line over the 8 ft line of the same render, keys 48, 60, 72, both harmonics, 50 to 250 ms; native against the `--b3-processor on` stage with the percussion of ymatrix1/nd-matrix-1#1186 and the corrected tables of ymatrix1/nd-matrix-1#1182. Run on a local merge of the three branches.

| Speed and level | With `--b3-percussion-envelope on` | With the legacy envelope |
|---|---|---|
| normal slow | -0.64 to +0.04 dB | +0.9 to +1.6 dB |
| fast | -0.64 to +0.05 dB | +7.9 to +8.6 dB (decay law) |
| soft | -0.61 to +0.12 dB | -2.1 to -1.3 dB |

The legacy envelope keeps its own decay constants, so use both options together for the firmware sound. EMPIRICAL (run, not a committed test: the three branches are separate).

## 3. What this changes against the plain weight swap

Replacing the 4' weight by `W_perc` alone leaves the partial in the dry sum: it misses `R(k)` (about -12 dB at the lowest ring word to +13 dB from the middle of the keyboard up) and takes the 0.7 dip.

## Implications

- `--b3-percussion-weights on` now follows the processor. Off (default) and `render_hash` are unchanged.
- The level of the partial against the drawbars is measured, so the `0.12` anchor is not used with this option.

## Follow-ups

1. A hardware clip with percussion to decide the default.
2. The 1.447 boost of Soft and the saturation above weight 0.08 are part of the processor path; only the linear range is modelled.
