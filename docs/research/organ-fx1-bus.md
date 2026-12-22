# Organ FX1 bus: the organ enters ungated at unity, and what that leaves of `K`

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 DSP images (`ns4_dsp_images.py`, `ns4_dsp_ldr.py --sram` and `--l2`), the settled ARM snapshot, factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `lle_engine_run --fx-routing firmware`, `sharc-org` (`tools/fx_input_path.py`), `ns4 render-patch`, the two videos of [organ-level-hardware-balance](organ-level-hardware-balance.md) and the one of [organ-piano-video-level](organ-piano-video-level.md). Numbers only; no hardware clip was recorded.
- **Question:** which FX1 input words does the organ (PNO core 1) transmit to, so which per-bus gain does it take? Does the SMP path really pass the DAC clip? Is the organ gain `K` still needed (OQ24, OQ86)?

Tags per `.agents/rules/provenance-in-code.md`. No native default changed.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The organ reaches FX core 1 on the strip word `+0x68`** (PNO core 2 TX words `24..27`, FX `DM 0xC0224..7`), not on a gated bus. | VERIFIED (run, seven programs) |
| 2 | **It takes no per-bus word and no gate: gain 1.0** into the output accumulator `DM 0xC2862`. The organ DAC fraction is `lane * 2 * 0.1866` = `lane * 0.3732`, which is what `--organ-level chain` already assumes. FX1 is not where `K` is. | VERIFIED (run) |
| 3 | With the rotary on, a second copy goes to `+0x70` (`DM 0xC022C`). Five FX1 records read it and the ARM holds them muted (`-0.05`), so it reaches no output here. | VERIFIED (run); what unmutes them is open |
| 4 | **The SMP path does not pass the DAC clip.** The 1.517 ring peak behind that reading left out the hold gain 0.21875 and counted a muted voice. The stroke reads 0.147 of the DAC. | VERIFIED (arithmetic on a measured ring peak) |

## 2. The words

### 2.1 The path

PNO core 1 runs the organ and its layer effects. It holds pointers into PNO core 2's data memory through the multiprocessor window (`DM 0xB0158..`: `0x0A2C0018` = TX word 24, `0x0A2C0040` = TX word 64; no pointer goes into the gated words `0..23`). PNO core 2 transmits an 80-word block: words `0..39` to FX core 1 at `DM 0xC020C` (strip `+0x50`), words `40..79` to FX core 2. TX word 24 is therefore FX core 1 strip `+0x68`.

FX core 1 copies strip `+0x68`, `+0x6C` and `+0x70` to `DM 0xC04A8`, `0xC04B0` and `0xC04B8` without a multiply ([lle-fx-stage-install](lle-fx-stage-install.md) round 41, [lle-fx-routing](lle-fx-routing.md) section 8).

### 2.2 Injection on the FX core 1 image

Four values 0.1, 0.2, 0.3, 0.4 at one word set, master word 1.0, 2,000 passes (`tools/fx_input_path.py FX/core1_sram.bin organ --level 0.1`):

| Poked | Held at | `0xC2862` (channel A) | `0xC286A` (channel B) | Output words `0xC04D8..` |
|---|---|---|---|---|
| `+0x68` | `0xC04A8` | 0.1 0.2 0.3 0.4 | 0 | channel A, 2x interpolated, times -0.1866 |
| `+0x6C` | `0xC04B0` | 0 | 0.1 0.2 0.3 0.4 | channel B, same |
| `+0x70` | `0xC04B8` | 0 | 0 | 0 |

The same values come out of the accumulators that went in: unity. That channel B is outputs 3/4 is ASSUMED.

### 2.3 Organ programs in the LLE

`lle_engine_run --fx-routing firmware`, note 60 velocity 100 at tick 2,000, 10,000 ticks, `--keep-boot-ports --volume 127 --fx-reverb off`. Peak absolute value of the four words:

| Program | Engine | Rotary | TX `24..27` | FX `0xC0224` | FX `0xC2862` | TX `32..35` (`+0x70`) |
|---|---|---|---|---|---|---|
| `B3 Old Forest` | B3 | off | 0.238955 | 0.238955 | 0.238955 | 0 |
| `B3 Shade` | B3 | on | 0.097315 | 0.097315 | 0.097315 | 0.097316 |
| `Solo n Walk B3` | B3 | on | 0.093788 | 0.093788 | 0.093788 | 0.093790 |
| `Vintage Vox J3` | Vox | off | 0.064239 | 0.064239 | 0.064239 | 0 |
| `Vox DC5` | Vox | off | 0.025513 | 0.025513 | 0.025513 | 0 |
| `Farfisa II` | Farfisa | off | 0.221653 | 0.221653 | 0.221653 | 0 |
| `Cathedral Pipes` | Pipe | off | 0.087648 | 0.087648 | 0.087648 | 0 |

In all seven, TX words `0..23`, `28..31` and `40..79` stay 0, the gated bus `0xC0458` stays 0 and `0xC286A` stays 0. The RMS of the FX1 host output over the PNO core 1 lane is 0.1865 (`B3 Old Forest`) and 0.1853 (`B3 Shade`), against 0.1866.

In `B3 Shade` the records of the third set (`DM 0xC2780 + 15 i`, `i` = 10..14, all five pointing at `0xC04B8`; `i` = 10 and 14 read) hold the target gain `0xBD4CCCCD` (-0.05, closed) and a smoothed state of 0.

**Not covered.** The rotary stage did not run in these runs (it needs the opt-in `FirAccel` and stage install of [b3-leslie-fir-accel](b3-leslie-fir-accel.md), which only `lle_golden` has). What a running rotary puts on `+0x68` against `+0x70` is not measured. It can change the signal, not the FX1 gain of `+0x68`. Reverb GLOBAL on and routing to outputs 3/4 were not run.

## 3. Why the organ bus looked open

The default harness wiring (`--fx-routing assumed`) writes the organ lane to `DM 0xC01BC`, the gated synth layer A bus, so it takes `0.25 * 3.25` = -1.80 dB and follows the synth fader. That is the wiring, not the instrument ([fx1-stage-gains](fx1-stage-gains.md) finding 7). `--fx-routing firmware` takes the words from the firmware's transmit buffers.

## 4. The SMP path and the DAC clip

[fx1-stage-gains](fx1-stage-gains.md) read a velocity 100 C4 as 1.61 of the DAC: ring peak 1.517 times 1.064 (`2.85 * 0.3732`). The 1.517 was `2 * 0.8467 * (0.4506 + 0.4454)`, with the two **level words** used as voice gains. The voice gain is the hold gain 0.21875 times the level word, and the SMP mutes the second voice ([smp-slew](smp-slew.md) s6, VERIFIED).

| Reading | Ring peak | DAC fraction (`ring * 2.85 * 0.3732`) | dBFS |
|---|---|---|---|
| `Velvet Grand` C4 velocity 100, real SMP image ([program-ranking](data/program-ranking.csv) `smp_peak_dbfs`) | 0.138 | 0.147 | -16.7 |
| Loudest of the 153 programs of that census | 0.193 | 0.205 | -13.8 |
| Same stroke, native `--piano-smp-ring` | 0.142 | 0.151 | -16.4 |
| The old arithmetic | 1.517 | 1.61 (clips) | +4.1 |

The census reads the ring tap, which covers the first 2,300 frames; the bus tap agrees ([smp-bus-tap](smp-bus-tap.md)).

Two statements in older notes move with it:

| Statement | Corrected |
|---|---|
| The SMP words put the piano chain 11.8 dB over the native default | Per level word, hold gain included, chain with the SMP words is `0.7464 * 0.21875 * 2.85` = 0.465 against 0.55: **-1.45 dB** |
| (rendered `Velvet Grand` C4, 1 s, peak) | native default 0.351 (-9.1 dBFS), `--firmware-piano-chain` 0.053 (-25.5), times 2.85 = 0.151 (-16.4): **7.3 dB under** the default, which also sums the voice the SMP mutes |

`level_chain.rs` holds the corrected figures (tests only).

## 5. Is `K` still needed?

**Verdict.** `K` is not a firmware gain, and the firmware organ and piano paths do not need it to balance each other. It is still needed next to the **default** piano. Removing it alone would be wrong; this note does not support a default change. Decision: [D1199](../decisions/D1199-the-organ-takes-no-fx1-word-k-stays.md).

### 5.1 The two levels that follow from the traces

| Section | FX1 word | Native render | Against the native default |
|---|---|---|---|
| Organ | 1.0 (s2) | `--organ-level chain` | 11.1 dB under (that is `K`) |
| Piano | 2.85 (+9.10 dB) | `--firmware-piano-chain`, then +9.10 dB | 7.3 dB under (`Velvet Grand` C4, s4) |

The native renderer has no FX1 stage, so the piano word is a constant gain on the finished render (`gain_db` in `organ_piano_video_level.py`; the only level-dependent stage after it, the default master compressor, is near unity at these levels, ASSUMED).

### 5.2 Organ against piano in three videos

Native organ-minus-piano level minus the video's, in dB. **Positive: the native organ is too loud.** The upload gain cancels. EMPIRICAL.

| Organ | Piano | [organ-piano-video-level](organ-piano-video-level.md), Pearl / Bambino | Part A (5 organ, 5 piano clips) | `z0UQuhlwkWI` (5 organ, 6 piano) |
|---|---|---|---|---|
| default (`K = 2.8`) | default | +2.5 / -0.9 | -8.0 | +2.5 |
| `chain` | chain + FX1 words | -1.2 / -4.3 | -6.7 | -0.1 |
| default (`K = 2.8`) | chain + FX1 words | +9.6 / +6.3 | -0.9 | +8.8 |
| `chain` | default | -8.2 / -11.7 | -13.7 | -6.4 |

| Pair | Mean absolute error over the three videos (first video: mean of its two) | Worst |
|---|---|---|
| default, default | 4.1 | 8.0 |
| `chain`, chain + FX1 | 3.2 | 6.7 |
| default, chain + FX1 | 5.9 | 9.6 |
| `chain`, default | 10.0 | 13.7 |

The last two columns are the ten organ clips of [D334](../decisions/D334-the-default-organ-level-stays-k-vox-17-organ-level-chain-and.md) and the piano clips of the same videos, re-run with today's build (`emu_vs_hw.py`, mean over clips of the RMS delta; the FX1 word added to the `--firmware-piano-chain` rows). D334 read the piano chain before its opt-in gained the hold gain and dropped the muted voice ([piano-optin-consumer-scales](piano-optin-consumer-scales.md)), so its chain figures are not comparable.

In the first video, the transcribed piano velocity moves the firmware pair (velocity -15 to +15) from +2.7 to -4.8 dB on Pearl and from -0.3 to -7.8 dB on Bambino.

### 5.3 What argues against calling it settled

| Point | Effect |
|---|---|
| The firmware organ lane is louder than the native `chain` render: +6.8 to +10.1 dB for the first video's preset, B3 mean +3.5 dB over 16 programs, Vox about 0 ([organ-level-per-engine](organ-level-per-engine.md), D315) | With the LLE lane in place of native `chain`, the first video reads **+7.5 / +4.3 dB** (organ too loud). The firmware pair's good score partly rests on the native organ reading low |
| The firmware pair is better than the default pair by under 1 dB on the mean, and worse on one of the four readings (Bambino) | Not a basis for a flip |
| Absolute level: the firmware pair is 7 to 11 dB under today's defaults | A flip is a loudness change for every program |
| Three uploaded videos with unknown mix processing | A hardware recording of one note each at a known velocity, fader and master volume decides it |

So the organ half of the level question is closed on the firmware side (no missing FX1 gain), and what `K` stands for is a level that the default piano also carries. It stays `EMPIRICAL` (OQ24).

## 6. Reproduce

```bash
cargo build --release -p nord-sharc -p nord-tools --bins
cargo build --release -p nord-core --bin ns4
# 2.2: the FX core 1 injection
uv run python tools/fx_input_path.py target/lle/img/FX/core1_sram.bin organ --level 0.1
# 2.3: one organ program (images as in golden-audio.md, PNO by ns4_dsp_ldr.py --l2)
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin "<program>.ns4p" target/lle/img/arm/eeprom.bin
target/release/lle_engine_run --dir target/lle/img --ticks 10000 --runs 1 --note-on 2000:60:100 \
  --keep-boot-ports --volume 127 --fx-reverb off --fx-routing firmware \
  --probe pno2:0xb0000:24 --probe pno2:0xb0018:4 --probe pno2:0xb001c:4 --probe pno2:0xb0020:4 \
  --probe pno2:0xb0028:40 --probe fx1:0xc0224:4 --probe fx1:0xc022c:4 --probe fx1:0xc0458:24 \
  --probe fx1:0xc2862:8 --probe fx1:0xc286a:8 --probe fx1:0xc2816:8 --probe pno1:0xb0158:8
```

Section 5.2: the first video by the command of [organ-piano-video-level](organ-piano-video-level.md) s7 (variants `chain-fx1*`); the other two by `tools/emu_vs_hw.py` with the variants `--organ-level chain` and `--firmware-piano-chain` on the organ and piano segments of `data/emu_vs_hw_segments.json` (`--confirmed-only`) and `data/ref_video_z0uqu_segments.json` (`--events-from data/piano_events_z0UQuhlwkWI.json`), then 9.10 dB added to the piano chain rows.

## Implications

- `--organ-level chain` needs no FX1 term. The gap it leaves to the hardware clips is not a per-bus word of FX1.
- A default change would have to move the organ (`chain`) and the piano (chain with the FX1 words) together, and needs the owner's approval and a hardware recording first. No default changes here.
- Read organ levels at FX1 output only with `--fx-routing firmware`.
- The piano reading with the SMP words is plausible: nothing clips.

## Follow-ups

1. Run a rotary program with the rotary stage running and read `+0x68` and `+0x70` (needs the `lle_golden` stand-ins in the firmware-routing path).
2. Find what unmutes the third record set (`i` = 10..14).
3. Hardware: one organ and one piano note at a known velocity, fader and master volume (OQ24, OQ86).
4. Find why the native `chain` organ reads under the firmware lane on some B3 programs (rotary, percussion, key-down weights).
