# Piano level decomposition: where the "8 dB" of the parity audit comes from

- **Checked:** 2026-12-18
- **Sources (local, never committed):** Part A demo video `_zksT69H30c`, factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, binary built from `main` at the audit commit; committed numbers [piano-level-clips.json](data/piano-level-clips.json); transcribed streams `data/piano_events_*.json` ([piano-transcription](piano-transcription.md)); audit [firmware-parity-audit](firmware-parity-audit.md) s3.2 and s4; guard `tools/piano_level_guard.py`.
- **Question:** The audit read the default piano render 8.5 dB over the Velvet clip and `--piano-slew-fw` 8.1 dB under it. Which stage carries the error, and does the hardware level lie between the two paths?

Reproduce (about 20 minutes, the slew renders are slow): `uv run python tools/emu_vs_hw.py --video <part A> --backup <ns4b> --ns4 <release ns4> --spec <spec> --workdir <dir> --out res.json --events-from transkun`, spec = the clips below with variants `default`, `vel-100` (`"velocity": 100`), `piano-chain`, `slew`, `chain+slew`, `legacy-level`; then `uv run python tools/piano_level_guard.py check res.json --candidate piano-chain`.

## 1. Result

**The error is the replay velocity, not a stage of the engine, and the hardware does not lie between the two paths: it lies at the default (within 3.4 dB on all six clips).** `tools/emu_vs_hw.py` renders at velocity 100 unless the variant sets one; the audit's hardware run (`fw_parity_audit.py hw-spec`) did not pass `--events-from transkun`, so Velvet was played at a uniform 100 against a performance whose median is about 50 ([piano-transcription](piano-transcription.md) s3, D79 had found the same for the older +9.7 dB). Emulator minus hardware, RMS dB, same clips replayed at the transcribed per-note velocities and pedal:

| Clip (notes) | default | uniform 100 | `--firmware-piano-chain` | `--piano-slew-fw` | chain + slew |
|---|---|---|---|---|---|
| Velvet Grand A:61 (188) | -2.2 | +8.0 | +0.4 | -12.5 | -9.9 |
| Felt Upright A:13 (144) | -3.4 | +7.9 | -0.7 | -15.6 | -13.0 |
| White Grand A:21 (212) | 0.0 | +5.4 | +2.6 | -15.9 | -13.3 |
| Pearl Upright A:23 (182) | -3.2 | +6.8 | -0.6 | -13.4 | -11.0 |
| Shimmer Upright A:62 (74) | +0.2 | +6.9 | +2.4 | -15.8 | -13.9 |
| Grand Pad A:43 piano + synth pad (127) | -0.2 | +8.8 | +2.2 | not run | not run |
| mean \|error\| | 1.5 | 7.3 | 1.5 | 14.6 | 12.2 |

Midnight is not in the clip set (no slice or transcribed stream of it exists locally). Absolute levels carry the unknown recording gain and the YouTube loudness of each video, so differences under about 3 dB are not resolved by these clips (D72).

## 2. Stages

| Stage | Law | Status | Effect on the clips |
|---|---|---|---|
| Stroke level `amplitude_q23` (velocity curve, stroke offset, key bytes, `level_q23`) | `n = rec[0x5E] + 2X + 60 - key`, [velocity_level](../../crates/nord-core/src/piano/velocity_level.rs) | VERIFIED against the ARM (default for `.npno`) | level slope against velocity: hardware 0.127 / 0.133 / 0.114 / 0.080, default 0.110 / 0.153 / 0.106 / 0.078 dB per unit |
| Layer gain `(v / 127)^2` | `downstream::layer_gain` | VERIFIED (D281, default) | none at the program default layer level |
| Voice gain word | default: engine envelope times `level`; `--piano-slew-fw`: SMP slew, hold gain `0.21875 * level` (`0.25 * 0.875`, `slew_voice.rs`) | slew VERIFIED bit exact on the oracle | **slew minus default = -10.2 to -16.0 dB per clip, mean -12.9; `20 log10 0.21875` = -13.2 dB**. This is the whole level gap of `--piano-slew-fw` |
| Receiver chain `0.7464` against legacy `0.55` per `y / 8192` | `downstream::receiver_path_sample_scale` | three stages VERIFIED (D280) | chain minus default = +2.2 to +2.7 dB, as `20 log10 (0.7464 / 0.55)` = +2.65 |
| Master level word `DM(0xB6518)` | `(volume / 127)^2` | VERIFIED, hardware start-up volume event ASSUMED | 1.0 at the defaults |
| Replay velocity | uniform 100 against the played median 43 to 65 | measurement | **default minus uniform 100 = -5.4 to -11.3 dB: the audit's "+8.5 dB"** |

The firmware arithmetic taken at face value (gain word 0.21875 `level`, receiver 0.7464) is 10 to 14 dB under every clip. So a stage that lifts the firmware gain words by about 13 dB is missing between the SMP gain words and the recording (candidates not yet decoded: the FX bus scale cell 2.5 = +8.0 dB that the layer sender uses with Reverb GLOBAL on, the unknown recording gain, further voices). The default engine unit `level` at gain 1 happens to sit inside the clips. This narrows OQ20; it does not close it.

## 3. Guard (D22)

`piano_level_guard.py check` over the six clips, against `default`: mean gap score change, worst clip change, mean \|RMS error\|.

| Candidate | mean score | worst clip | mean \|RMS\| (base 1.54) | Passes |
|---|---|---|---|---|
| `--firmware-piano-chain` | +0.013 | +0.12 | 1.49 | **no** (mean score worse) |
| `--piano-slew-fw` (5 clips) | +1.44 | +4.13 | 14.6 against 1.80 | no |
| chain + slew (5 clips) | +1.20 | +2.90 | 12.2 | no |
| `--legacy-piano-level` | -0.05 | +0.89 | 2.91 | no |

No default changes. The chain moves 152 programs by a median 1.7 dB and gains 0.05 dB of mean error on clips that cannot resolve 3 dB, with the Grand Pad (piano + synth) clip 0.12 worse in score and 2.4 dB louder.

## Implications

- The audit's rank 1 item (140 programs, -14.5 dB) is a flag that is 13 dB under every clip, not a default that is 8.5 dB over one; nothing flips and nothing is wrong with the default level at the played velocities (mean error 1.5 dB over six clips).
- Hardware-clip comparisons of piano programs must pass `--events-from transkun`; `fw_parity_audit.py hw-spec` output is run with it from now on.

## Follow-ups

- The missing +13 dB between the SMP gain words and the DAC: trace the layer sender scale cell for the piano stream (2.5 with Reverb GLOBAL on) and the System default of Reverb GLOBAL; a single-note recording at a known velocity and level (OQ20).
- Re-run the guard when a clip with a known recording level exists; add Midnight and Bright Imperial / Bright Felt slices.
