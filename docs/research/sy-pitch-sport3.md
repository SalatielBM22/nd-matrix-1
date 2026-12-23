# The writer of the Sample pitch entry `e`: the voice cores, over the SY's serial port 3

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 images (`ns4 inspect --verify --unpack`, all six segment checksums OK; `ns4_dsp_images.py`, `ns4_dsp_raw.py --sram`); `sharc-disasm` listings of the SY and the voice cores; the factory bank (one program, `3 Vlns Mellotron`, and one library sample, `Carina Accordion 1_PS`); `lle_engine_run --fx-routing firmware`; `sharc-ref`.
- **Question:** Who writes the 16-bit entry `e` at `DM(0x9354A + voice)` that the SY's audio interrupt turns into the step of a sample voice?

Tags follow `.agents/rules/provenance-in-code.md`. Addresses, counts and derived values only.

## 1. Answer

The three synth voice cores (PNO core 2, ORG core 1, ORG core 2) write it. Each sends `e = FPACK(pitch word)` of its 16 voices on a serial link to the SY, and the SY's **serial port 3 receive DMA** puts the words into the table. No ARM message, SY store or external-port chain is involved, which is why none of the earlier hunts found a writer.

## 2. What the earlier hunts looked at (not repeated)

| # | Hunt | Looked for | Result |
|---|---|---|---|
| 1, 2 | [sy-pitch-entry-writer](sy-pitch-entry-writer.md) s1 to s6 (D105) | ARM messages of load, bind, note-on and MIDI; literals and tables in the ARM; `FPACK` and stores in the SY and SMP listings | none names the window |
| 3 | s7 (D111) | init script replay, ring refill model, SY interrupt sweep, opcode handlers 1 to 15 | no window write |
| 4 | s8 (D112) | the real packed sample stream, 224 handler fills | no write, no pitch word in the stream |
| 5 | [sy-flash-bus-hunt](sy-flash-bus-hunt.md) (D141, D176) | external-port DMA chains, flash bus, offset table, SMP chip | 0 window words |
| 6 | [sy-flash-service-hunt](sy-flash-service-hunt.md) (D196) | the ARM's claimed flash service | lands in staging |
| 7 | [sy-pitch-writer-static-census](sy-pitch-writer-static-census.md) (D219) | 313 ARM call sites | none names the window |
| 8 | [sy-fifo-bias-census-rerun](sy-fifo-bias-census-rerun.md) (D224) | SY census with the FIFO index bias | unchanged |
| 9 | [sy-pitch-ffs-route](sy-pitch-ffs-route.md) (D293) | file lookup and a real `.nsmp4` as flash | no store |
| 10 | [sy-pitch-store-census](sy-pitch-store-census.md) | all 820 SY `DM` stores | none names the table |
| 11 | [lle-flash-reads](lle-flash-reads.md) (D428) | library served as flash, completed note-on | no store to `e` |
| 12 | [sy-pitch-entry-feed](sy-pitch-entry-feed.md) (D1085), [golden-audio](golden-audio.md) s15 | live store watch with the SY interrupt unblocked | no message, store or modelled DMA write |

All twelve watched the ARM link, SY core stores or the external-port DMA. The model had no serial **receive** for the SY ([sharc-sru-routes](sharc-sru-routes.md) s1: SPORT3 is the one input, pin 10), and nobody followed what the voice cores transmit to the SY.

## 3. Method: follow the only input the model did not have

| Step | Finding | Tag |
|---|---|---|
| SY start-up writes its SPORT chain pointers | `CPSP3A = 0x935C5`, `CPSP3B = 0x935CD`; SPORT3 is the only receiver (`SPTRAN` clear) | VERIFIED (listing) |
| Those descriptors (SY data) | port B: 16 words to `0x9354A` (modifier 1), then 24 words discarded; port A: 32 words to `0x9355A`, then 8 discarded. Together slots 0 to 47 of the table, 40 words per port | VERIFIED (memory, `fw_route::sy_pitch::check_rx`) |
| Transmit descriptors of the voice cores (`fw_route_descriptors`) | PNO core 2 sends 40 words, ORG core 1 sends 16 and ORG core 2 sends 24 from `DM(0xB0050)` / `DM(0xC0050)`: 40 + 40 | VERIFIED |
| Voice code of the three cores | each voice stores `FPACK(2 v)` of its per-voice pitch float `v` at `DM(DM(0xB2EF4) + voice)`, `DM(0xB2EF4)` = the buffer of the pass + `0x50` | VERIFIED (listing) |

So port B takes PNO core 2 (voices 0 to 15) and port A takes ORG core 1 then ORG core 2 (voices 16 to 47). Which core drives which pin, and the order of the two ORG cores on the shared line, are board wiring: **EMPIRICAL** (the word counts fit exactly and a chord lands in key order, section 4).

## 4. The values are `FPACK(pitch_word(key))`, bit for bit

`lle_engine_run` with 44 held notes, keys 40 to 83, read from the voice cores' transmit buffers: 16 words on PNO core 2, 16 on ORG core 1 and 12 on ORG core 2, rising with the key. Compared with `FPACK` of `sinc::pitch_law::pitch_word(pitch_q16(key, 0, 0, 0, 0))`:

| Key | 40 | 41 | 44 | 56 | 60 | 72 | 83 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Word sent = `FPACK(word)` | `0x01F2` | `0x020F` | `0x0273` | `0x04E6` | `0x062C` | `0x0C58` | `0x13A7` |

VERIFIED (run; test `firmware_entry_matches_the_words_the_voice_cores_send`). The keys cover both `FPACK` branches (denormal and normal) and all three cores.

## 5. One SY interrupt renders two frames

With the firmware's entry the step of section [sy-smp-audio](sy-smp-audio.md) s4 is **twice** that of the modelled entry, because the modelled one (`0x316` for key 60) had been fitted to the step, not read. The difference is the interrupt rate:

- The resampler `0x1C10EE` runs its filter twice per call, at `pos` and `pos + step`, and then advances `pos` by `2 step`. On the oracle with a sine, the second (packed) 40 word slice of the frame holds the source halfway between the plain samples of successive interrupts (test `the_packed_slice_holds_the_frame_halfway_to_the_next_interrupt`). VERIFIED.
- The SY's serial ports use 20 slot frames (`SPMCTL`, `NCH = 19`) and its DMA blocks are 40 words, two serial frames. ASSUMED reading (the descriptors alone do not fix the rate, [audio-clock](audio-clock.md) s4).
- So the SY runs one interrupt per voice core pass (21,701 Hz), and the step per **output** frame is `FUNPACK(e) / word(zone)`, which for `e = FPACK(word(key))` is exactly the native pitch.

The LLE ran **two** interrupts per pass (`SY_ISRS = FRAMES_PER_PASS`, ASSUMED), and the fitted entry was half the real one. The two errors cancelled in pitch.

## 6. On the running model

The runs of this section used the opt-in flag `--sy-pitch-link` (with firmware routing), which section 8 made the default: it copies the voice cores' buffers into the table before each SY pass, runs the SY once per pass and leaves the stand-in entry out.

| 14,000 ticks, one note | Entry `DM(0x9354A)` | Step `DM(0x9242D)` | Partials of the output (Hz) |
|---|---|---|---|
| key 60, stand-in (then the default) | `0x316` | `0x00CEC5D9` | 261.6, 523.3, 784.9, 1308.1 |
| key 60, link | `0x62C` | `0x019D8BB2` | 261.6, 523.3, 784.9, 1308.1 |
| key 67, stand-in | `0x4A0` | `0x00CE15FA` | 260.8, 521.5, 782.3, 1303.8 |
| key 67, link | `0x940` | `0x019C2BF4` | 260.8, 521.5, 782.3, 1303.8 |

EMPIRICAL (runs; the sample is the stroke for key 60, bound by the harness to every zone, so key 67 sounds the key 60 stroke at its zone's step). Runs without the flag kept their digests.

```bash
NS4_LLE_DIR=target/lledir NS4_LLE_SAMPLE=target/smp/sample.nsmp4 cargo test --release -p nord-tools --bin lle_engine_run with_the_link
```

```bash
NS4_LLE_DIR=$PWD/target/lledir cargo test --release -p nord-sharc --bin sharc-ref two_frames
```

## 7. Baseline for one interrupt per pass (2026-12-22)

Golden `sy-key`, 9,000 ticks, on `main` with `arm/sample.nsmp4` = the Carina Accordion 1 member and `arm/eeprom-sample.bin` = factory "Acoustic Guitar" (`tools/make_program_eeprom.py`). "Flip" is a temporary, uncommitted local patch: one SY interrupt per pass, the stand-in entry at `FPACK(word(key))`, both frames tapped.

| | SY stream hash | First sample (frame) | SY peak | Host peak |
|---|---|---:|---:|---:|
| Today | `2e8a76c8e061c0b1` | 2062 | 0.6239 | 0.0826 |
| Flip | `87ebbedf55e6c2e9` | 2080 | 0.6239 | 0.0826 |

- Aligned at the first sample, the two SY streams differ by at most `5.96e-8` (the packed word's lost low bit) over 14,000 frames. EMPIRICAL (run).
- The flip starts 18 frames (9 passes) later: the SY takes one ARM pair per interrupt, so messages arrive half as fast. The default flip has to settle this (D205, D275).
- No difference from the per-interrupt rate and gain ramps is visible on note-on. Release was not exercised.
- Not measured: release timing, the D205 voice census.
- Three image tests fail on `main` with these inputs, unrelated to this note: the two `sy_key_*` audio tests of `sample_layer_gate.rs` and `without_the_entry_the_voice_is_a_dc_level`.

## 8. The default flip (2026-12-22, [D1213](../decisions/D1213-sy-once-per-pass-and-pitch-link-by-default.md))

The LLE now runs the SY once per pass, taps both frames of each interrupt and links the voice cores to the pitch table whenever `sy`, `pno2`, `org1` and `org2` are loaded. The SMP keeps two interrupts per pass. `--legacy-sy-two-isrs` restores the previous run.

**Pacing.** The ARM pacing and the end of the boot burst were counted in interrupts (D275, D283). Both are now counted per pass, so the SY takes 2 pairs per interrupt and leaves the burst at feed 100. Ten SAMPLE programs of the factory bank (the list of [sy-fifo-pace-census](sy-fifo-pace-census.md)), all chips loaded, Carina Accordion 1 bound as the stand-in sample, note 60:

| | Programs that voice | First SY sample (pass) |
|---|---|---:|
| Legacy (2 interrupts, 1 pair each) | 10 of 10 | 1823 |
| 1 interrupt, 2 pairs | 10 of 10 | 1822 |
| 1 interrupt, 1 pair (temporary local patch) | 10 of 10 | 1831 |

One pair per interrupt starts the note 18 frames late. With 2 it starts 2 frames early, because the stand-in entry message is no longer sent. EMPIRICAL (runs). The real ARM pair rate on this path is unknown (ASSUMED, D275).

**Same sound where nothing else changed.**

| Run | Difference from legacy |
|---|---|
| `--legacy-sy-two-isrs` | none: golden `sy-key` 9,000 ticks matches the pin written before the change, engine digests equal |
| Golden `sy-key`, default | same first frame (2062), same SY peak (0.6239), samples within `5.96e-8` (the packed word's low bit) |
| Engine, all chips, default routing | same waveform 2 frames earlier, within `8.7e-7` after the shift; `1.1e-8` without a shift when the stand-in message is still sent |

**Firmware routing was dropping half the SY stream.** `fw_route::sy` copies the newest SY frame into the voice cores once per pass. With two interrupts per pass, every other SY frame never arrived. Voice 0 as delivered: the mean sample step across a pass boundary was 2.91 times the step inside a pass, and is 1.01 times now. EMPIRICAL (temporary print of the delivered words). Its output therefore changes by more than a shift.

**The pitch entry now carries what the voice core does.** The stand-in wrote slot 0 from the struck key. Through the link, on the same census, key 60:

| Program | Table words `DM(0x9354A..)` | Legacy |
|---|---|---|
| Finger Bass (layer octave -1) | `0x316` (key 48) | stand-in `0x316` = half of key 60, sounds 523 Hz |
| Choral Pad (layers +1, 0, -1) | `0xC58 0x62C 0x316` | one word in slot 0, the other layers have none |

Limit: the stand-in sample feed still sends the zone data of note 60, so an octave-shifted layer sounds 261 Hz in the LLE where the keyboard would play another octave.

Not measured: release timing against hardware, OS v1.68 (the link checks the v1.66 ring addresses and stays off if they differ, with a warning).

## Implications

- The pitch of a sample voice is computed by the synth voice core, not by the ARM or the SY: the entry follows whatever that core does to the voice pitch.
- `--sample-pitch fw` (native) now uses `e = FPACK(word(key))` (`sinc::step_join::entry_for_key`). The step it gives differs from the former modelled entry only by the rounding of `FPACK`. The default stays equal temperament.
- The writer of `e` is no longer open (OQ22, [audio-remaining](audio-remaining.md) row 2).
- The LLE runs one SY interrupt per pass since section 8, so what the SY counts per interrupt (step and gain slewing) now runs at the rate this note reads from the hardware.

## Follow-ups

1. The SMP interrupt also steps over the second slot of its frame (D200). Whether it renders two frames needs its own oracle check.
2. The native engine takes the entry from the struck key only; bend, glide and vibrato reach the sample voice through its own multipliers, not through `e`.
3. The packed slice is unpacked by the voice core as the second frame; the native engine needs no change for it.
4. Board wiring of the two serial inputs and the order of the ORG cores on port A: a board photo or a second program that sends distinct values per core would confirm it.
