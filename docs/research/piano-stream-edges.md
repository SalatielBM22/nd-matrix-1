# Piano sample stream: start, loop seam and the one-sample-per-frame step limit

- **Checked:** 2026-12-23
- **Sources:** factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (vendor data, local only, D20), all 38 `.npno` entries; `piano/smp_voice.rs` (bit-exact voice model, [smp-voice](smp-voice.md)); [smp-slew](smp-slew.md) s3 (wrap, stop, step); [piano-sample-end](piano-sample-end.md) (D255); [piano-dsp-path](piano-dsp-path.md) (cents law). No DSP or ARM run in this note.
- **Question:** the ROADMAP item "Edge handling of the sample stream and the step limit of one decoded sample per frame": what is still different in the engine, and does the step limit matter?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. What was already done

| Point | State |
|---|---|
| Loop wrap at `F-8` by `F-7` | engine default since D255 (`piano/sample_loop.rs`) |
| In-loop decay `F+6` | engine default since D255 |
| Stop at `F-9` | only strokes without loop reach it; the engine fades them out (D243) |
| Step above 1 | no DSP clamp; the voice decodes noise (VERIFIED, smp-voice s5) |

Left: the samples the kernel reads at the two edges (the engine repeated the edge sample, ASSUMED, and read the file past the loop end), and whether any note needs a step above 1.

## 2. Step limit

The voice decodes one sample per DSP frame (43,402.34 Hz), a factory stroke holds 35,000 samples per second, so a note can be at most `12 log2(43402.34 / 35000) = 3.73` semitones above its root.

| Census over 4,141 mapped keys (`semitones = key - root + tuning / 100`) | Result |
|---|---|
| Highest key above its root | 1.43 semitones (Wurlitzer 2) |
| Keys over the limit, unbent | 0 |
| Keys over the limit, pitch stick up 2 semitones (manual p.18, p.23) | 0 |
| Keys over the limit, stick up and master tune +50 cents | 2 (both Wurlitzer 2) |

Tag: VERIFIED (files; `piano_stream_census`, s5). The sound's own key map keeps the step below 1. **No step limit is added to the engine.** The ARM writer only produces `cents <= 0` ([piano-dsp-path](piano-dsp-path.md), EMPIRICAL). What it does with the 2 keys that could exceed 1 is not observed, so a clamp would be a guess.

## 3. Stream edges

| Edge | Hardware | Tag | Engine before |
|---|---|---|---|
| Positions 0 and 1 of a stroke | the kernel reads `h[-2], h[-1]` of the stroke record (`+0x14`, `+0x1C`): one history ring serves the predictor and the kernel | VERIFIED against the voice model (`stream_edge` test `taps_match_the_bit_exact_voice_model_from_the_first_position`); the ARM writes this history per voice after the start request ([smp-voice-pitch](smp-voice-pitch.md), D205, ARM messages replayed in the LLE) | repeated sample 0 |
| Last 3 positions before the loop end | the sample after `loop_end - 1` is the one at `loop_start` | VERIFIED against the voice model with the smp-slew s3 wrap (`taps_match_the_voice_model_across_the_loop_wrap`) | read the file past the loop end |
| First positions after a wrap | the older taps are from before the loop end; they equal the four samples before the loop start | VERIFIED (census below) | same values |
| End of a stroke without loop | voice freed at `counter >= F-9`, 4 positions early | VERIFIED (smp-slew s3) | not modelled: the D243 fade is silent there |

| Census over 32,392 decoded channels | Result |
|---|---|
| Channels with a non-zero record history | 31,238 |
| Looped channels | 23,675 |
| Looped channels whose 4 samples before the loop end differ from those before the loop start | **0** (the re-decode after a wrap gives the file's samples) |
| Looped channels whose 4 samples after the loop end differ from those after the loop start | 43 |
| Largest difference at a stroke start (any kernel phase) | 379 units of 1/8192 |
| Largest difference at a loop seam | 72 units of 1/8192 |

## 4. Engine switch and what it changes

`PianoLayer::firmware_stream_edges` (`--piano-stream-edges`, `piano/stream_edge.rs`), default **off** (D22). It applies to `.npno` strokes under the two SMP interpolators; SFZ, WAV, synthetic sounds and `Cubic` are unchanged. Away from the edges the output is the plain kernel call, bit for bit.

| Guard | Result | Tag |
|---|---|---|
| Switch off against `origin/main`, 17 factory programs (`ns4 render-patch`, notes 48, 60, 67, velocity 100, 12 s hold, 13 s) | 17 of 17 byte-identical WAV | EMPIRICAL (local run) |
| Switch on against off, same renders | 11 identical or below -100 dB max; largest -100.9 dB RMS residual, -67.6 dB max difference re peak | EMPIRICAL |
| Switch on against off, `PianoLayer` alone, 38 pianos, every 5th key from 24, velocity 100, 20 s | largest residual -65.5 dB, largest sample difference -35.7 dB re note peak, inside the first 10 ms; later differences only on Wurlitzer 2 (-47.7 dB) and Mellow Upright (-67.9 dB) | EMPIRICAL |

The second and third rows were measured with scripts that are not committed.

Not modelled: the four positions the hardware plays before position 0 if the ARM starts the counter at 0 (about 0.1 ms; the ARM's initial counter is not observed), and the stop at `F-9`.

## 5. Reproduce

```bash
cargo run --release -p nord-tools --bin piano_stream_census -- ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
cargo test -p nord-core --lib stream_edge
```

## Implications

- The piano stream edge rule is now the hardware's behind one switch. A default flip needs the owner (D22); the change is a click-level detail at note start and a few loop seams.
- The one-sample-per-frame limit needs no engine code for factory pianos.

## Follow-ups

1. ARM run: the initial counter of a note-on record.
2. Owner: whether to make the switch the default (criteria of D22: algorithm and ARM history write observed in runs, initial counter not).
