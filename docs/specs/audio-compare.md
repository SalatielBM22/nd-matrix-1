# Audio compare (`audio_compare`)

Status: implemented (bean `ns4-a7cq`) · Checked 2026-11-28

Generic comparison of two renders of the same material: alignment, level, null depth, spectral and envelope error, and a pass/fail verdict. It knows nothing about instruments, engines or firmware; any two WAV files with the same sample rate work. The first users are the fast-engine (HLE) against exact-engine (LLE) renders and the emulator against hardware clips, but the tool only sees samples.

| Item | Where |
|---|---|
| Library | `crates/nord-tools/src/audio_compare/` (one file per concern, each with unit tests) |
| Binary | `crates/nord-tools/src/bin/audio_compare.rs` (`cargo run --release -p nord-tools --bin audio_compare -- ...`) |
| Reuses | `wav_io` (WAV read), `band_response::fft` (radix-2 FFT), `band_response::noise` (test noise) |
| Related, not replaced | `tools/emu_vs_hw.py` (hardware clip ranking, Python, per-note onsets from an event file), `tools/piano_decay.py` (per-octave partial T60) |

## 1. Inputs

- WAV, float 32 or PCM 16, mono or stereo (any channel count is read), same sample rate in both files. A rate mismatch is an error (exit 2), never resampled.
- Optional note list (JSON, section 6) that names time windows of the reference timeline.
- Mono against stereo (or any channel-count mismatch) compares the mean mix; the text report says so and `channels.reference` / `channels.test` carry the counts.
- Different lengths are allowed: the metrics run on the common range after the lag (section 2) and the report carries both lengths, the trims and `length_diff_s`.

## 2. Pipeline

1. **Hygiene.** NaN and infinite samples become 0 (counted, `nonfinite`), denormals (`0 < |x| < f32::MIN_POSITIVE`) become 0 (counted), samples with `|x| >= 1 - 1/32768` are counted as clipped. All maths runs in `f64`. A render with a non-finite sample fails the verdict.
2. **Mono mix.** `m[i] = mean over channels`. Lag, level, null, spectrum and envelope use the mix. With equal channel counts above one, level and null are also computed per channel.
3. **Silence.** A render is silent when every channel peaks at or below `1e-6` (-120 dBFS). Both silent: `both_silent` (pass, no NaN). Identical samples (including two all-zero renders): `exact`. One silent: `gap_test_silent` or `gap_ref_silent`, reported with finite numbers (floored dB values) and failed by the `silence_gap` check.
4. **Alignment** (section 3.1). The test is shifted by the lag; both are cut to the common range.
5. **Metrics** on the common range (sections 3.2 to 3.5), overall and per note segment.
6. **Verdict** (section 4).

## 3. Metrics

`R` is the aligned reference, `T` the aligned test, `n` frames. dB values are clamped to `[-120, +120]`; amplitude at or below `1e-6` reads `-120` (so silence never gives `-inf` or `NaN`). Notation: `db(x) = 20 log10(x)`.

### 3.1 Alignment

| Quantity | Definition |
|---|---|
| Correlation | `c[k] = sum_i r[i] t[i+k]` for `|k| <= search-lag`, by one zero-padded FFT of length `nextpow2(window + search-lag)` |
| Window | starts at the earlier of the two onsets (first `|x| >= 1e-4`), `align-frames` frames per signal |
| `lag` | `k` of the best peak: **`t[i + lag]` matches `r[i]`**, so a positive lag is a late test. Ties go to the smallest `|k|` |
| Polarity | the best positive peak is used when its normalised value is at least 0.3, otherwise the best negative peak (then `inverted` is true) |
| `correlation` | `c[lag] / sqrt(sum r^2 * sum t^2)` over the window |
| `at_search_edge` | `|lag| == search-lag`: the true lag may be outside the window (fails the verdict) |
| `ambiguity` | height of the strongest other local maximum of `|c|` over the chosen one; information only |
| Common range | reference frames `[max(0,-lag), min(n_ref, n_test - lag))`, test frames shifted by `lag` |

Limit: a stationary periodic tone repeats every period, so `ambiguity` is near 1 and the lag may land on a neighbouring period; keep `search-lag` below half the period of the lowest sustained partial, or use renders with an attack. A polarity-inverted tonal pair cannot be told apart from a half-period shift; a polarity-inverted noisy pair is found (test `inverted_polarity_is_found_when_nothing_correlates_positively`).

### 3.2 Level and null depth

| Metric | Formula |
|---|---|
| `rms_ref_db`, `rms_test_db` | `db(sqrt(mean(x^2)))` |
| `rms_diff_db` | `rms_test_db - rms_ref_db` (test minus reference) |
| `peak_*_db`, `peak_diff_db` | `db(max abs x)`, same difference |
| best gain `g` | `sum(R T) / sum(T^2)` (0 when `T` is silent); `best_gain_db = db(abs g)`, `inverted` when `g < 0` |
| residual | `E = R - g T` |
| `null_db` | `db(rms(E) / rms(R))`. More negative is better. `-120` is a perfect null |
| Silent reference | `-120` if the test is silent too, otherwise `+120` (the best gain would hide the gap) |

Per channel (equal channel counts above one): `rms_diff_db` and `null_db` of each channel with the mono lag.

### 3.3 Spectral error per band

Fixed analysis: FFT length 16384, periodic Hann window, hop 8192, whole frames only (one zero-padded frame when the range is shorter). Per frame the one-sided mean-square spectrum is `P[k] = 2 |X[k]|^2 / (N sum w^2)` (`k = 0` and `N/2` not doubled); frames are averaged. A full-scale sine reads -3.01 dB in its band (test `a_full_scale_sine_reads_minus_3_db_in_its_band`).

| Layout (`--bands`) | Centres |
|---|---|
| `octave` | `1000 * 2^k` Hz, `k = -5..4` (31.25 Hz to 16 kHz), edges `fc * 2^(+-1/2)` |
| `third` (default) | `1000 * 2^(k/3)` Hz, `k = -15..12`, edges `fc * 2^(+-1/6)` |

The top band ends at 22.6 kHz (octave) or 18.0 kHz (third); content above that is not compared, which matters at 96 kHz. Band level `L = 10 log10(max(sum of P[k] for bins with centre frequency in [lo, hi), 1e-12))`. A band takes part when `max(L_ref, L_test) > -90 dB` and it holds at least one bin. Then:

| Metric | Formula |
|---|---|
| `diff_db` of a band | `L_test - L_ref` |
| `mean_diff_db` | signed mean of `diff_db` over the taking-part bands (0 if none) |
| `mean_abs_db` | mean of `abs(diff_db)` |
| worst band | band with the largest `abs(diff_db)` (lowest frequency on ties); `worst_diff_db`, `worst_centre_hz` |

`worst - mean` is the shape error left after removing a pure level offset.

### 3.4 Envelope: attack and decay

Per note segment (or the whole range when no note list is given). Constants are inherited from `tools/emu_vs_hw.py` (section 7).

| Metric | Definition |
|---|---|
| Envelope | `env = moving average of abs(x)` over `round(0.002 fs)` frames, centred, zero padded |
| `attack_ms` | `(first i with env >= 0.9 peak) - (first i with env >= 0.1 peak)` in ms. None when `peak < 1e-3` |
| Level track | 10 ms hops, `h[j] = 10 log10(mean square of hop j)`, floored at -120 |
| Decay fit | least-squares line of `h` from the loudest hop to the last hop before the first hop at or below -80 dB; needs 8 hops |
| `decay_db_s` | slope of that line per second |
| `t60_s` | `-60 / decay_db_s` when `decay_db_s < -0.5`, else none (a steady tone has no T60) |

Unlike `tools/emu_vs_hw.py` (decay after a note release) the decay runs from the peak to the end of the segment, so the note list chooses what is measured: end the segment at the release for a sustain decay, or make it start at the release for a tail.

### 3.5 Hygiene counters

`nonfinite`, `denormals`, `clipped` for `[reference, test]`; `channels`, `frames.reference`, `frames.test`, `frames.compared`, `frames.reference_trimmed`, `frames.test_trimmed` (frames cut by the lag or the shorter file) and `length_diff_s`.

## 4. Verdict, defaults and ratios

Every threshold below is **ASSUMED** (no hardware evidence yet): a loose "same sound" bar, to be tightened per use with the flags. Each metric becomes a check with `ratio` = error over limit (1.0 on the limit, larger is worse, capped at 1000). The worst ratio of a report is the sort key of `--batch`.

| Check | Value | Default limit (flag) | Ratio |
|---|---|---|---|
| `nonfinite_samples` | count in either file | 0 | 1000 if any |
| `silence_gap` | one side silent | none allowed | 1000 if a gap |
| `lag_frames` | `abs(lag)` | 32 (`--max-lag`) | `value / limit` |
| `lag_at_search_edge` | best lag on the search edge | none allowed | 1000 if on the edge |
| `length_diff_s` | `abs(n_test - n_ref) / fs` | 0.1 s (`--max-length-diff-s`) | `value / limit` |
| `no_overlap` | no common frames | none allowed | 1000 |
| `rms_diff_db` | `abs(rms_diff_db)` | 1.0 dB (`--max-level-db`) | `value / limit` |
| `peak_diff_db` | `abs(peak_diff_db)` | 2.0 dB (`--max-peak-db`) | `value / limit` |
| `null_db` | `null_db` | at most -20 dB (`--max-null-db`) | `10^((null - limit) / 20)` (linear residual over the limit residual) |
| `channel_rms_diff_db`, `channel_null_db` | worst channel | as the two rows above | as above |
| `band_mean_abs_db` | `mean_abs_db` | 2.0 dB (`--max-band-mean-db`) | `value / limit` |
| `band_worst_abs_db` | worst band | 6.0 dB (`--max-band-db`) | `value / limit` |
| `extra_clipped_samples` | `clipped_test - clipped_ref` | 0 (`--max-extra-clips`) | `value / limit`, 1000 for a zero limit |
| `<note>.rms_diff_db`, `.peak_diff_db`, `.null_db` | per note segment | as above | as above |
| `<note>.segment_empty`, `.segment_gap` | segment outside the range, one side silent | none allowed | 1000 |
| `attack_diff_ms` | `abs(attack_test - attack_ref)` | 5 ms (`--max-attack-ms`) | `value / limit` |
| `t60_diff_pct` | `abs(t60_test - t60_ref) / t60_ref * 100` | 20 % (`--max-t60-pct`) | `value / limit` |
| `attack_diff_ms_only_in_*`, `t60_diff_pct_only_in_*` | the metric exists on one side only | none allowed | 1000 |

A metric that is absent on both sides (a steady tone has no T60) is skipped. The verdict passes when every check passes. Exit code: 0 all pass, 1 any fail or error, 2 usage or I/O error.

Search settings (also ASSUMED): `--search-lag` 2400 frames (50 ms at 48 kHz; clamped to the window length, since correlation is zero beyond it), `--align-frames` 262144 (5.5 s at 48 kHz), `--bands third`.

## 5. Command line

```text
audio_compare <reference.wav> <test.wav> [--notes notes.json] [options]
audio_compare --batch manifest.json [options]
```

| Option | Meaning |
|---|---|
| `--json` | JSON only on stdout (no text) |
| `--json-out FILE` | also write the JSON (single: the report, batch: the summary) |
| `--full` | batch: embed every pair's full report in the JSON summary |
| `--bands octave\|third` | band layout |
| `--search-lag N`, `--align-frames N` | alignment window |
| `--max-lag`, `--max-length-diff-s`, `--max-level-db`, `--max-peak-db`, `--max-null-db`, `--max-band-mean-db`, `--max-band-db`, `--max-attack-ms`, `--max-t60-pct`, `--max-extra-clips` | thresholds of section 4 |

## 6. Note list and batch manifest

Note list (`--notes`, or inline in a manifest): an array, or an object with a `notes` array, of `{"label": "C4 v64", "start_s": 0.5, "end_s": 1.5}`. `label` is optional (`note<i>`); times are seconds on the reference's own axis, `0 <= start_s < end_s`. A segment outside the compared range fails (`segment_empty`). Without notes one implicit whole-range segment is scored for attack and decay only.

Manifest (`--batch`), a bare array of pairs or:

```json
{"thresholds": {"max-null-db": -30},
 "pairs": [{"label": "sound A v64", "reference": "a_ref.wav", "test": "a_test.wav",
            "notes": "a_notes.json",
            "thresholds": {"max-t60-pct": 30}}]}
```

- Paths are relative to the manifest's directory. `notes` is a path or an inline list.
- Settings precedence: defaults, manifest `thresholds`, pair `thresholds`, command-line flags. Keys are the flag names without dashes (`_` also works); `bands` takes a string.
- Output: one table, worst first (`label, pass, ratio, worst check, lag, rms dB, null dB, band dB`), then one `SUMMARY_JSON {...}` line. `--json` prints the summary (`total`, `passed`, `failed`, `errors`, `worst_label`, `pairs` sorted by `worst_ratio` descending, ties in manifest order). A pair that cannot be read is an `error` row with ratio 1000 and does not stop the run. A manifest without pairs is an error (exit 2).
- A matrix of sounds by velocities is one pair per cell, with the cell in the label.

## 7. Determinism and provenance

- No threads, no randomness, no clock. FFT length, window and hop are constants; every sum runs in a fixed order in `f64`. JSON numbers are rounded to 3 decimals (6 for seconds, 2 for Hz) and `-0.0` is written `0.0`, so a last-bit difference of `log10`, `sin` or `cos` between platforms cannot change the text. The golden digest test (`golden_digest_of_the_synthetic_pair_report`) pins the full JSON of one synthetic pair.
- Every default and constant carries a tag in its doc comment. All are `ASSUMED` (tool conventions): thresholds, search window, floors (-120 dB, -90 dB band floor, -80 dB decay floor), clip level, onset level, polarity fallback 0.3, FFT 16384. The envelope constants (2 ms smoothing, 1e-3 attack floor, 10 ms hop) are inherited from `tools/emu_vs_hw.py`, where they are heuristics without recorded evidence, so they stay `ASSUMED` here. Nothing is `VERIFIED` or `EMPIRICAL`. What would confirm the thresholds: a known-good pair (the same render twice, then a render with a known edit) swept against them; record the result in `docs/research/`.

## 8. Tests

Synthetic signals only (no vendor audio, D20 and D128):

| Behaviour | Test |
|---|---|
| Known delay recovered (both signs), edge flagged, half-period not mistaken for inversion, inversion found for noise | `align::tests` |
| Known gain gives the known dB, added noise gives the computed null depth, polarity flag | `level::tests`, `compare::tests` |
| Sine with known gain, delay and noise: lag exact, level within 0.1 dB, null within 0.5 dB | `compare::tests::sine_with_known_gain_delay_and_noise_gives_the_known_metrics` |
| Identical renders: `exact`, null -120, pass | `compare::tests::identical_renders_are_an_exact_match_and_pass` |
| Silence (both, one side, near silent), lengths, clipping, non-finite, denormals, stereo | `compare::tests`, `signal::tests` |
| Band layout and levels, T60 and attack against constructed values | `spectrum::tests`, `envelope::tests` |
| Manifest parsing, sorting, errors, CLI exit codes | `batch::tests`, `cli::tests` |
| Golden digest of the JSON report of one synthetic pair | `json::tests` |

## 9. Out of scope

Sub-sample alignment, resampling, drift correction (a render that slowly changes speed), perceptual loudness (LUFS) and psychoacoustic models, per-channel lag, and any Nord, piano or LLE specific logic.
