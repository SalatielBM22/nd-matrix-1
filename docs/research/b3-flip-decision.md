# B3Wheels default flip (D225): per-program evidence, why five programs read dark, and a recommendation

**Status 2026-12-17:** the owner approved the flip and it is applied as recommended in section 3 (`B3Wheels` + `K`, engine rotary, no firmware Leslie or tail; opt-out `--legacy-b3`). The table below was measured before the flip; the `default` column of [data/b3-flip-table.csv](data/b3-flip-table.csv) is now the flipped default (equal to `b3w_k`) and `legacy_b3` is the old default (`+0.52` / `+7.63`). The `b3w`, `b3w_les` and `b3w_les_tail` columns are pinned to `K = 1` with `--organ-level legacy`. Recorded in [D225](../DECISIONS.md#d225-organ-presence-gap-re-run-on-the-merged-note-stream-b3wheels-stays-opt-in-flip-criterion-proposed).

- **Checked:** 2026-12-16
- **Sources (local, never committed):** `C:/tmp/leslie_census/w_NN/wav` (LLE `pno1` captures of the 16 B3 programs, OS v1.66, D304), `ns4 render-patch` of this tree (release), `NS4_LESLIE_TAIL` file from `tools/fx_leslie_tail.py`, [b3-leslie-fir-tail](b3-leslie-fir-tail.md) and its [census](data/b3-leslie-tail-census.csv). Convention of `compare_core_lle.py`: one note C4 velocity 100, mono, held `0.0875..0.2375 s`, LLE DAC = host `x` + 6.02 dB, share = `10 log10(E 2-8 kHz / E 20 Hz..21 kHz)`. Measured with [`tools/b3_flip_table.py`](../../tools/b3_flip_table.py); numbers in [data/b3-flip-table.csv](data/b3-flip-table.csv).
- **Question:** (1) why `Reggae`, `70s Rock`, `Praise Split`, `The Gospel II` and `Squabble` read too dark against the LLE once the 370-tap tail is on, while the other 11 B3 programs do not; (2) is there a wiring or parameter cause to fix; (3) what does the owner need to decide the `B3Wheels` default flip of D225.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | The five are **not** a rotor, drive or ring-advance effect. Their setups are ordinary (four are `Slow`, drive `0` to `1.02`, amp off; `70s Rock` is `Stop`, drive `5.98`, amp on) and two other `Slow`, drive 0, amp-off programs (`Praise Bass`, `Jazz Split`) read bright. The split is whether the 2-8 kHz energy of the LLE note is **signal or floor** | EMPIRICAL (table, section 2) |
| 2 | Four of the five (`Reggae`, `Praise Split`, `Gospel II`, `Squabble`) register the high drawbars in layer A (`2'`, `1 3/5'`, `1 1/3'`, `1'`: `Reggae` `1'` = 5, `Praise Split` `2'` = 8 and `1'` = 8, `Gospel II` `2'` = 8 and `1'` = 5, `Squabble` `2'` to `1'` all 8). Their LLE 2-8 kHz share is `-12.4` to `-24.5` dB: the band is the drawbar partials. The other programs have a LLE share of `-41.6` to `-57.0` dB: almost no signal there | EMPIRICAL (drawbars from `ns4 convert --to-json`, LLE shares) |
| 3 | In the native `B3Wheels` render the band holds a component that does **not** scale with the organ level `K = 2.8`: `--organ-level firmware` lowers the 2-8 kHz share by `7.3` to `8.8` dB (`K` is `+8.94` dB) in nine programs and by `0.0` to `-0.7` dB in the programs whose band is signal. The unscaled part is `-69 dB` RMS, `30 dB` under the signal, its band share is `-6 dB` (the first 10 ms hold the key click at `-31 dB`) | EMPIRICAL (`b3w` against `b3w_k` on `Jazz Split`: `x_K = K s + n`, `n = (K x - x_K) / (K - 1)`) |
| 4 | So the census compared the native render **without `K`**: the signal sat 9 dB low, the unscaled floor filled the share of the floor programs (`+5` to `+19` dB "too bright") and the tail's `-3` to `-7.5` dB shift (it adds low-frequency energy, level `+4.5` dB, and no 2-8 kHz energy) moved them all by about the same amount. For the programs whose band is signal the share was right before the tail and `-5` to `-8` dB after it. Same tail, different starting point | EMPIRICAL (share shift of the tail: `-3.0` to `-7.5` dB in 13 programs, `-0.0` and `-0.2` in `Old Forest` (rotary off) and `Meditation II`, `+10.7` in `70s Rock`) |
| 5 | With `K` the mean level gap of `B3Wheels + --leslie firmware + tail` goes from `-9.10` to **`-1.78 dB`** (MAE `2.97`) and the mean 2-8 kHz share error from `+5.18` to `+1.14 dB` (MAE `6.29`). `--organ-level firmware` is the existing wiring: D225's own criterion already includes it, the census just ran without it. **No engine change is needed or made** | EMPIRICAL (16 programs) |
| 6 | What stays after `K`: in the four signal programs the native 2-8 kHz band is `7.7` to `9.2` dB below the LLE in absolute terms (level + share), with and without the tail. **It is the native Leslie stage, not the B3Wheels sum** (section 4): with the rotary off the LLE shares are matched within `-2.1` to `+2.1` dB and the absolute shortfall is `3.6` to `4.5` dB (the level of `K`); the LLE Leslie leaves share and level unchanged (`-0.2` to `+2.4` dB share, `-2.1` to `+0.1` dB level) while native `--leslie firmware` + tail lowers the share by `4.5` to `6.7` dB and raises the level by `0.8` to `2.0` dB | EMPIRICAL (LLE runs with the rotary off, section 4) |
| 7 | `70s Rock` is a different case: the share error is `-1.2` before the tail, `+9.4` with it and `+20.1` with `K` (it grows with level) and flips to `-14.1` with `--amp-path engine` (`+tail +K`). The cause is the firmware **amp drive stage** (`amp` on, drive `5.98`), not the Leslie; the default engine path has the same excess (`+34.4`) and the default with `--amp-path engine` `+9.5`. `Meditation II` (organ + sample layer) is `+16` to `+20` dB in every variant, including the default: the sample layer, not the organ | EMPIRICAL |

## 2. The 16 programs against the LLE `pno1` lane

Cells are `level error / 2-8 kHz share error` in dB, native minus LLE (positive = louder / brighter). Columns: `default` = engine path with the engine rotary; `b3w` = `--tone-source b3wheels` (engine rotary); `+K` = `--organ-level firmware`; `Leslie` = `--leslie firmware --leslie-ring advance`; `tail` = `NS4_LESLIE_TAIL`. The last column is the share change when `K` is added to `+tail`: about `-8.9` where the band is a floor, `0` where it is signal.

| Program | LLE dB | LLE 2-8k | default | b3w | b3w+K | b3w+Leslie | +tail | +Leslie+K | +tail+K | share shift of K (tail) |
|---|---|---|---|---|---|---|---|---|---|---|
| Windhoek B3 II | -22.1 | -57.0 | +11.3 / +12.6 | +4.5 / +9.4 | +7.1 / +2.7 | -0.3 / +16.5 | +2.1 / +13.2 | +4.2 / +7.8 | +6.0 / +4.9 | -8.2 |
| Solo n Walk B3 | -11.9 | -55.9 | -4.3 / +4.8 | -13.6 / +10.0 | -6.5 / +1.4 | -23.2 / +18.3 | -18.7 / +14.2 | -15.9 / +9.5 | -11.4 / +5.4 | -8.8 |
| B3 Shade | -21.2 | -52.6 | +5.9 / -2.7 | -5.1 / -1.7 | +3.6 / -9.4 | -14.4 / +7.7 | -9.9 / +2.8 | -5.5 / -1.0 | -1.0 / -5.7 | -8.5 |
| Ready ta Scream | -19.4 | -52.4 | +4.1 / +2.1 | -5.7 / +4.9 | +3.1 / -3.2 | -14.8 / +14.2 | -10.2 / +8.7 | -5.9 / +5.4 | -1.3 / +0.0 | -8.7 |
| B3 Chords n Solo | -23.4 | -51.3 | +1.2 / +1.5 | -10.0 / +6.7 | -3.1 / -1.5 | -17.6 / +15.8 | -13.1 / +11.7 | -10.7 / +7.2 | -6.2 / +3.1 | -8.6 |
| B3 Bassline | -24.6 | -41.6 | +2.6 / -3.8 | -9.3 / +1.0 | -0.4 / -3.4 | -14.9 / +9.1 | -8.2 / +1.6 | -6.0 / +1.2 | +0.8 / -5.8 | -7.4 |
| B3 Praise Bass | -20.1 | -47.6 | -3.6 / +0.9 | -14.1 / +3.0 | -5.2 / -2.1 | -17.0 / +10.8 | -11.9 / +6.2 | -8.1 / +3.0 | -3.0 / -1.5 | -7.7 |
| B3 Old Forest | -16.1 | -45.0 | -1.5 / +15.2 | -10.5 / +5.2 | -1.8 / -2.2 | -10.5 / +5.2 | -10.5 / +5.2 | -1.8 / -2.2 | -1.8 / -2.2 | -7.3 |
| B3 Reggae | -21.8 | -24.5 | -2.9 / +7.5 | -12.2 / -4.3 | -3.3 / -4.5 | -15.1 / -0.9 | -10.3 / -6.0 | -6.2 / -1.4 | -1.4 / -6.3 | -0.4 |
| B3 70s Rock | -18.4 | -45.1 | -2.9 / +34.4 | -2.2 / +24.5 | -1.2 / +30.1 | -6.4 / -1.2 | -3.8 / +9.4 | -3.0 / +20.1 | -1.6 / +20.4 | +10.9 |
| B3 Dual Samba | -19.6 | -17.1 | -2.6 / +12.1 | -14.1 / +0.9 | -5.1 / +0.9 | -15.1 / +7.1 | -10.8 / +4.1 | -6.1 / +7.1 | -1.9 / +4.1 | +0.0 |
| B3 Praise Split | -23.1 | -12.4 | -1.7 / +5.4 | -15.0 / -2.1 | -6.1 / -2.1 | -17.9 / -1.2 | -12.2 / -5.8 | -9.0 / -1.2 | -3.3 / -5.9 | -0.0 |
| The Gospel II | -24.3 | -22.1 | +0.7 / +6.4 | -11.8 / -2.0 | -2.9 / -2.1 | -17.1 / -0.7 | -11.3 / -5.6 | -8.1 / -1.4 | -2.4 / -6.3 | -0.7 |
| B3 Jazz Split | -19.4 | -52.2 | -1.9 / +2.6 | -12.1 / +8.2 | -3.2 / -0.4 | -14.7 / +17.3 | -10.1 / +11.8 | -5.8 / +8.5 | -1.2 / +3.1 | -8.8 |
| B3 Squabble | -24.9 | -14.2 | -1.2 / +6.7 | -12.5 / -2.9 | -5.2 / -2.9 | -14.9 / -2.0 | -8.9 / -7.6 | -7.6 / -2.0 | -1.6 / -7.6 | -0.0 |
| B3 Meditation II | -27.8 | -27.8 | +5.0 / +16.3 | +2.8 / +18.3 | +3.8 / +17.4 | +2.0 / +19.0 | +2.2 / +18.9 | +1.1 / +20.0 | +2.8 / +18.5 | -0.4 |
| B3 Synth Layer (no LLE) | - | - | -24.1 / -33.7 | -30.4 / -30.5 | -28.1 / -32.9 | -31.0 / -29.8 | -29.6 / -31.5 | -29.6 / -32.2 | -26.3 / -35.5 | -4.0 |
| Church Layer 1 (no LLE) | - | - | -21.8 / -17.0 | -22.1 / -36.3 | -22.3 / -31.7 | -22.2 / -37.1 | -22.3 / -30.7 | -22.4 / -33.0 | -22.6 / -25.5 | +5.2 |
| NS4 Palette (no LLE) | - | - | -21.0 / -30.2 | -20.9 / -38.4 | -20.9 / -38.3 | -20.9 / -37.9 | -20.9 / -38.0 | -20.9 / -37.9 | -20.9 / -38.0 | -0.0 |
| Vibra-Spin Whl (no LLE) | - | - | -24.8 / -4.5 | -26.2 / -3.7 | -26.1 / -3.8 | -26.2 / -3.7 | -26.2 / -3.7 | -26.1 / -3.8 | -26.1 / -3.8 | -0.1 |

Programs without a `pno1` LLE lane (rows marked "no LLE") are B3 layers inside organ+synth, organ+piano or organ+sample programs routed through `pno2`, `smp` or `sy`; the cells are the native `level / 2-8 kHz share` in dB, absolute. They only show how far each variant moves the render (e.g. `Church Layer 1` share `-36.3` to `-25.5`); no LLE reference exists for them here. The 33 organ-engine programs of the [chain-tap census](data/chain-tap-census.csv) hold **20** with an enabled B3 layer (16 on `pno1`, 4 on other lanes); the "27 B3 programs" of [audio-remaining](audio-remaining.md) row 9 is not reproducible from the census, so this table lists 20.

### Summary over the 16 (mean error, in brackets the mean absolute error)

| Variant | Level dB | 2-8 kHz share dB | Level, 14 without `70s Rock` / `Meditation II` | Share, same 14 |
|---|---|---|---|---|
| `default` (engine path now) | `+0.52` (3.34) | `+7.63` (8.43) | `+0.45` (3.25) | `+5.10` (6.02) |
| `b3w` | `-8.81` (9.71) | `+4.95` (6.56) | `-10.11` (10.75) | `+2.59` (4.44) |
| `b3w + K` | `-1.65` (3.85) | `+1.18` (5.38) | `-2.07` (4.05) | `-2.05` (2.76) |
| `b3w + Leslie` | `-13.23` (13.48) | `+8.44` (9.19) | `-14.81` (14.81) | `+8.37` (9.06) |
| `b3w + Leslie + tail` | `-9.10` (9.63) | `+5.18` (8.30) | `-10.28` (10.58) | `+3.89` (7.46) |
| `b3w + Leslie + K` | `-5.90` (6.56) | `+5.04` (6.18) | `-6.60` (7.21) | `+2.89` (4.19) |
| `b3w + Leslie + tail + K` | `-1.78` (2.97) | `+1.14` (6.29) | `-2.12` (3.09) | `-1.48` (4.42) |

The `-13.23`, `+8.44`, `-9.10` and `+5.18` rows reproduce the [tail census](b3-leslie-fir-tail.md) to the second decimal.

## 3. Recommendation for the owner (applied by the flip, see the status above)

1. **If `B3Wheels` is flipped, flip it with `K`** (`--organ-level firmware` resolving for `B3Wheels`, as D225's criterion already says) and **with the engine rotary**: `b3w + K` is within `0.13` dB of the tail row on mean level (`-1.65` against `-1.78`, MAE `3.85` against `2.97`) and the best `B3Wheels` row on share without the two outliers (`-2.05`, MAE `2.76` against `+5.10` / `6.02` for `default`).
2. **Do not make `--leslie firmware` + tail part of that flip.** The tail moves the mean level error by `-0.13` dB against `b3w + K` and gives no share gain (`+1.14` against `+1.18`, MAE `6.29` against `5.38`), costs 71 M MAC/s, and its coefficients are a local boot capture (D128, D306), so a default cannot depend on it.
3. **The evidence is not unanimous, so the flip stays the owner's call.** `default` is closer on level (MAE `3.34` against `3.85`) while `b3w + K` is closer on share. The only oracle used here is the LLE (firmware); recordings of the hardware are not used. This table is one note C4 velocity 100 per program against one lane, so it measures spectrum and level at one point, not chords or release.
4. What would change the call: the 8 dB high-drawbar deficit of finding 6 (it hits exactly the bright registrations a player hears) and the amp stage of `70s Rock`; both are to be explained from the firmware.

## 4. LLE-only decomposition: the same programs with the rotary off

Method: the ARM recalls the program from the `.ns4p`; clearing bit `0x80` of byte 103 of the factory file (the rotary flag; `ns4 convert` round-trips are not accepted by the ARM, the LLE then plays the default program) gives the LLE `pno1` lane of the dry organ, same note and window. Native renders use the same patched file (rotary off). Data: [b3-dry-lle.csv](data/b3-dry-lle.csv) (16 programs).

| Program (signal programs) | LLE Leslie minus dry: level / share | native `b3w+K` dry to `+Leslie+tail+K`: level / share |
|---|---|---|
| Reggae | `+0.1 / -0.2` | `+0.8 / -4.5` |
| Praise Split | `-1.2 / +1.5` | `+0.9 / -5.4` |
| The Gospel II | `-2.1 / +2.4` | `+1.2 / -5.9` |
| Squabble | `-0.3 / +0.4` | `+2.0 / -6.7` |

Dry (rotary off, 16 programs, native minus LLE): `b3w + K` level `-2.84` dB (MAE `3.91`), 2-8 kHz share `+2.55` (MAE `4.60`), absolute 2-8 kHz `-0.29` dB mean; `default` level `+0.03` (MAE `2.66`), share `+9.68` (MAE `10.12`). In the four signal programs the dry `b3w + K` share error is `-2.1`, `+1.0`, `+2.1`, `-0.5` dB: the drawbar partials and their balance are right; the `3.6` to `4.5` dB absolute shortfall equals the level (`K` is low by about `4` dB for these four, `2.8` is a mean over programs). So the high-drawbar deficit of finding 6 splits into about `4` dB of `K` and about `5` dB of Leslie-stage tilt.

## 5. What stays open

- The origin of the K-independent 2-8 kHz component (finding 3, `-69 dB` RMS, band share `-6 dB`). Not isolated here: the key click (`organ/keyclick.rs`, ASSUMED constants, TD-04) is in the first 10 ms but the component persists at `-62` to `-71 dB` to 0.3 s. After `K` and the tail the absolute 2-8 kHz level of the nine floor programs is `-2.0` dB mean against the LLE (`-6.7` to `+11.0`, `Windhoek B3 II` the high one), so the component is about the size the LLE shows in total there; whether it is the same physical component is ASSUMED.
- The share tilt of the native firmware Leslie + tail (finding 6): the firmware word or lane gain that keeps the LLE Leslie share-neutral is not identified; the amp drive stage of `70s Rock` (finding 7).
- No 27-program reference: the census reproduces 20 B3 programs, 16 with an LLE `pno1` capture; the 4 on other lanes have none in this setup.

## Implications and follow-ups

1. The "five dark programs" are a measurement artefact of comparing without `K` plus a real, separate 2-8 kHz signal deficit; the tail is not the cause and needs no change.
2. Next: find in the firmware what keeps the LLE Leslie output level- and share-neutral against the dry lane (the lane mixer sends and the Leslie element words `E-28..E-25`, [b3-leslie-lane-mixer](b3-leslie-lane-mixer.md)) and why the native stage plus tail tilts `-4.5` to `-6.7` dB; implement that word in the core once it is named. No core change is made here because no firmware word is identified yet.
3. Re-run [`tools/b3_flip_table.py`](../../tools/b3_flip_table.py) whenever the `B3Wheels` source, the tail or `K` changes; the table is the flip evidence.

## Reproduce

```powershell
uv run python tools/fx_leslie_tail.py target/bulk/pno_core1.script C:\tmp\leslie_tail.bin
uv run python tools/b3_flip_table.py --ns4 target/release/ns4.exe --programs factory_programs `
  --lle-dir C:\tmp\leslie_census --summary C:\tmp\leslie_census\summary.csv --tail C:\tmp\leslie_tail.bin `
  --out docs/research/data/b3-flip-table.csv `
  --extra "Program/Bank E/B3 Synth Layer.ns4p" "Program/Bank E/Church Layer 1.ns4p" "Program/Bank A/NS4 Palette.ns4p" "Program/Bank E/Vibra-Spin Whl.ns4p"
```
