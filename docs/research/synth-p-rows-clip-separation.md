# Synth P rows and filter gain: what the committed evidence separates, and the three measurements still missing

- **Checked:** 2026-12-19 (`main` @ `94810982`)
- **Sources:** [firmware-parity-audit](firmware-parity-audit.md) s3 rows 2 and 3 and [data/firmware-parity-audit-programs.csv](data/firmware-parity-audit-programs.csv); [data/synth-filter-gain-clips.csv](data/synth-filter-gain-clips.csv) (16 Part A synth clips, D194 / D201); [synth-rows-unison](synth-rows-unison.md); [synth-filter-gain-by-type](synth-filter-gain-by-type.md); [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md); [firmware-laws-parity-audit](firmware-laws-parity-audit.md) (the D22 bar); D22, D136, D194, D201, D276, D326, D336. Tool: `tools/synth_flag_guard.py` (committed numbers only, no audio).
- **Question:** bean `ns4-85lr`: does one hardware clip separate `--synth-filter-gain` (78 programs over) and `--synth-oracle` (67 over) from the default, or are they research aids? What can be shown without the local clips, the factory bank or the oracle?

No code and no default changed (D22).

## 1. What can and cannot be shown here

| Claim | Without local data | Needs local data |
|---|---|---|
| 78 and 67 programs "over" (3 dB RMS or 500 Hz) reproduce from the committed per-program CSV | **Yes**: `synth_flag_guard.py` sums the `over` column: 78 and 67 (test `committed_audit_counts_match_the_published_78_and_67_over`) | no |
| Direction of the move per family (moved = audit rule, 0.05 dB or 5 Hz) | **Yes** (s2) | no |
| The D22 bar on the 16 committed clip numbers | **Yes** (s3): both flags fail it | no |
| The same bar on current main (D276 Ladder24 law, D326 cutoff LFO law, D336 rate, the D323 to D327 defaults changed the chain after the CSV was cut on 2026-12-07) | **No**: the CSV predates them | the 16 clip slices, `emu_vs_hw.py`, the factory bank (s4, run 1) |
| Which of the two P-row factors (`sqrt 2` coupling, per-type gain) the hardware prefers | **No** | one single-voice recording with the filter open and closed (s4, run 2) |
| Whether the oracle filter gain (+2.7 to +6.7 dB, ORG core 2) exists on the hardware path after the filter | **No** (the LLE synth lane is silent, [golden-audio](golden-audio.md) s7) | an LLE synth render or a hardware level measurement (s4, run 3) |
| NaN, Inf, silence, peak above 1.0 | **Yes** (s2.1: finite in 351 x 3 renders; peak and silence only in the committed sweep): 0 new in 384 programs for both flags (`new_over_0dbfs`, `new_non_finite`, `panics` of `firmware-parity-audit.json`) | the re-run only confirms |

## 2. The two flags move level in opposite directions, by design (384 programs, default render at 48 kHz)

| Flag | Family | Moved | Lower | Higher | Over 3 dB | Median dB |
|---|---|---|---|---|---|---|
| `--synth-oracle` | synth | 57 | 42 | 15 | 35 | **-3.83** |
| | piano+synth | 75 | 48 | 27 | 30 | -0.52 |
| | organ+synth | 4 | 2 | 2 | 2 | +0.19 |
| | organ+piano+synth | 4 | 3 | 1 | 0 | -0.15 |
| `--synth-filter-gain` | synth | 77 | 34 | 43 | 37 | +1.03 |
| | piano+synth | 119 | 41 | 78 | 41 | +0.36 |
| | organ+synth | 5 | 1 | 4 | 0 | +1.34 |
| | organ+piano+synth | 6 | 1 | 5 | 0 | +0.64 |

Reading: `--synth-oracle` makes pure synth programs quieter (median -3.8 dB) because the coupled rows replace the fitted SHAPE triangle / MULTI / SUPER rows with the oracle rows times `sqrt 2` ([D194](../DECISIONS.md#d194-the-fitted-shape-triangle--multi--super-rows-are-the-oracle-rows-times-the-missing-filter-gain-opt-in---synth-p-coupled-and---synth-oracle-rows-times-sqrt-2-plus-the-unison-lane-weights-default-flip-is-the-owners-call)); `--synth-filter-gain` makes them louder (the per-type gain table, 43 of 77 up). There is no single defect to find in `synth/p_words.rs`, `synth/p_block.rs` or `synth/filter_gain.rs`: the unit tests of D194 and D201 already pin the rows and the table to the oracle CSV, and the 78 / 67 counts are the size of a deliberate level change on a 384-program set, not a symptom. This is EMPIRICAL (one render per program, one note set).

### 2.1 Fresh census on current main with the v1.66 factory bank (`synth_census`, note 60, velocity 100)

`synth_census` over the 351 factory programs with an enabled synth layer (the bank, 3,143,490,731 bytes, downloaded in this session; one note, synth layer RMS change, not the audit's four-note mix), eight processes of `--every 8` (one process runs out of memory in this container after about 108 programs). Per program: [data/synth-p-rows-census.csv](data/synth-p-rows-census.csv).

| Flag | Moved (> 0.05 dB) | Lower / higher | Over 1 dB | Over 3 dB | Median dB | Range dB |
|---|---|---|---|---|---|---|
| `--synth-oracle` | 131 | 89 / 42 | 91 | 71 | -1.37 | -8.92 to +6.02 |
| `--synth-p coupled` (rows only) | 113 | 93 / 20 | 71 | 58 | -3.26 | -8.92 to +0.98 |
| `--synth-filter-gain` | 201 | 77 / 124 | 155 | 88 | +0.73 | -7.96 to +5.26 |

All values finite (no NaN, no Inf) in the 351 x 3 renders. The oracle rows drive the downward move on part of the set: the `-7.96 dB` step (= `20 log10 0.4`) (seen on 3 of the first 108 programs; the count over the 351 was not taken) is the idle row 1.0 of SHAPE square, `Other` (sine, sub, sync) and FM programs replaced by the 0.4 anchor ([`PTableSpec::oracle`](../../crates/nord-core/src/synth/p_words.rs)). That anchor is the weakest link: the oracle says row 1.0 puts native on the ORG stage (VERIFIED within 0.1 dB, three SHAPE square programs, one sine, two FM), and the 0.4 is carried over from the saw's hardware fit by the equal `P[16] = 0.25` words (EMPIRICAL, no clip of those waves is in the 16). Not measured: silence and peak against 1.0 in this run (`synth_census` reports RMS only); the committed audit sweep (2026-12-18, four notes per program) covers them, but not this run's 351 x 3 renders and not a later main (s1).

## 3. The D22 bar on the committed clips (`python tools/synth_flag_guard.py`)

Bar: mean score not worse than the default, no clip worse by more than 0.3 in score, none whose absolute RMS delta grows by more than 3 dB ([firmware-laws-parity-audit](firmware-laws-parity-audit.md) s2, `synth_validate.py`).

| Variant | Mean score (default 2.708) | Mean abs RMS delta (default 3.39 dB) | Clips over the bar | Verdict |
|---|---|---|---|---|
| `--synth-oracle` | 2.640 | **2.77** | `synth_80s` score 1.16 to 1.65; `synth_megaline` RMS -0.90 to -4.42 dB | FAIL |
| `--synth-filter-gain` | 2.685 | 4.08 | `super_lp24_sidechain` 5.00 to 5.44, `synth_80s` 1.16 to 1.78; `synth_sineplk` +2.99 to +7.48 dB, `super_lp24_oopad` +0.25 to +4.80 dB | FAIL |

`--synth-oracle` is the better of the two: it lowers the mean error on 16 clips, and one of the two clips it hurts, `synth_80s`, is a Ladder24 program (`synth_megaline` is MULTI + SUPER x3 LP12 and has no such explanation). D276 (law) and D336 (rate defect, [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md) s1.1) changed exactly that model after the CSV was cut: `synth_80s` went 1.26 to 1.22 and its RMS delta -22.3 to -7.4 dB under the rate fix. So the score blocker was measured against a Ladder24 path that has since moved. The committed numbers cannot say whether it still blocks (ASSUMED stale, not shown). The audit rows (Smooth Lead score 0.00, A:25 +0.40 / +0.12) are on current main and are two clips: neither flag helps either of them.

## 4. What is missing, and the local commands

Run here, after the cloud network allowed `assets.nordkeyboards.com` (s2.1): the factory bank download and the 351-program census. Not run: everything below, because no hardware clip slice, no Part A video and no `target/fw_unpacked/` oracle exist in the cloud container.

1. **Re-run the 16-clip guard on current main for both flags.** Needs the Part A video, the v1.66 factory backup and `target/release/ns4`:

   ```bash
   uv run python tools/emu_vs_hw.py --video <PartA.webm> --backup ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --ns4 target/release/ns4 --spec docs/research/data/emu_vs_hw_segments.json --workdir <dir> --confirmed-only --only synth_lead synth_crunch synth_silkpad synth_filterbank synth_sineplk synth_megaline synth_horizon super_lp24_horizon super_lp24_sidechain super_lp24_oopad super_lp24_believer synth_12db synth_phat3 synth_80s synth_leaky pianopad_grand --out hw-synth-rows.json
   ```

   The variants `default`, `synth-oracle` and `synth-filter-gain` are already in the segment spec. Replace all six score and RMS columns (`default`, `synth-oracle`, `synth-filter-gain`) of `data/synth-filter-gain-clips.csv` from the same run (a stale baseline or a stale RMS would keep the old blockers), run `python tools/synth_flag_guard.py`. If `--synth-oracle` passes (mean not worse, `synth_80s` and `synth_megaline` inside the bar), the flip needs a decision, the usual re-baseline (`render_hash`, listing the programs that move, 57 + 75 of the 384 here) and the owner's OK; if it still fails, retire it in `--help` and the GUI as a research aid.
2. **Separate the two factors on one note.** One clip, one key, one panel setting written down: a SAW layer with the filter fully open and the same key with the cutoff closed to about 1 kHz, level in dBFS from the line out (the recording asked for in s6 of the Boxxx note covers a Ladder24 program; this one covers LP24). The emulator side:

   ```bash
   B=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
   for f in "" "--synth-oracle" "--synth-filter-gain"; do cargo run --release -p nord-core --bin ns4 -- render-patch "<entry in the bank>" --backup "$B" --events <one-key.json> --velocity 100 --wav "out$f.wav" $f; done
   ```

   Filter open separates the oscillator row from the filter gain; closed separates the filter gain from the row.
3. **Does the oracle filter gain exist after the filter?** `tools/synth_e2e_oracle.py` and the 22-program table of D201 need `target/fw_unpacked/` and the ORG core 2 oracle; the question is whether the gain is a property of the filter or of the oracle harness's input scaling. Without an LLE synth render ([golden-audio](golden-audio.md) s7) only a hardware level measurement answers it.

## Implications

1. Neither flag has a clip that separates it from the default; on the committed numbers both fail the D22 bar, `--synth-oracle` on `synth_80s` (a Ladder24 clip, possibly stale) and `synth_megaline` (RMS, not Ladder24). The bean's first criterion stays open; its alternative (retire as research aids) needs run 1 first, because the blocking clip moved.
2. The 78 and 67 programs are a deliberate level change (down 3.8 dB median for oracle, up 1.0 dB for the per-type gain), not a rendering defect: no code change is justified.
3. The counts and the verdict are now reproducible by command and test, so a re-run only replaces the clip CSV columns.

## Follow-ups

- Run 1 above, then decide flip or retire for `--synth-oracle`; if retired, mark `--synth-filter-gain` too (D201 already says no flip).
- Run 2 and 3 for the factor split; until then the P-row factors stay `ASSUMED` in code.
- OQ57 (re-fit the P-table cutoff factors under the firmware envelope law) is the other route that would change these rows.
