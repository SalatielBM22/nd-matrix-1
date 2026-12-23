# The range of the LFO word, and what it does to the cutoff

- **Checked:** 2026-12-23, OS v1.66.
- **Sources (local, never committed):** `lle_engine_run` with "Dual Gates" (triangle LFO) in the EEPROM, `sharc-disasm` of `PNO/core2_sram.bin`, the ARM harness (every word of `kFltFreq`, `kLFODst`, `kLFOAmt`, `kLFOWave`), `tools/lle_lfo_output.py`. Data: [data/synth-lfo-output.csv](data/synth-lfo-output.csv), [data/synth-lfo-arm-words.csv](data/synth-lfo-arm-words.csv).
- **Question:** the full scale of the LFO stage output `DM(0xC1E37)`, `ASSUMED` since D207 ([synth-env-oracle-trace](synth-env-oracle-trace.md) s7).

## Result

| Item | Finding | Tag |
|---|---|---|
| Output | code at pc `0x1272a0..0x12732d`: `smooth(wave + DM(0xC13A9)) * 2^29`, so `(wave + 1) / 4` as a Q31 fraction | VERIFIED (code) |
| Offset word | `DM(0xC13A9) = 1.0` for every destination 0..3, amount and waveform written | VERIFIED (ARM run) |
| Probed | triangle at phases 0, 1/4, 1/2, 3/4 (written by message): `0.25, 0.5, 0.25, 0.0` | VERIFIED (run) |
| Waves | the wave routines return `-1..1` (triangle `0x12538C` probed; the others read from the code) | VERIFIED / code only |
| Cutoff term | `512 * (amt / 2) * (wave + 1) / 4 = 64 amt (1 + wave)` semitones: `0 .. 128 amt` | VERIFIED (D207 law with the range above) |
| Compensation | the ARM's cutoff word stays `(knob - 52) << 24` with the LFO on the cutoff (knob 39 and 80) | VERIFIED (ARM run) |

So the LFO only **opens** the filter from the knob's cutoff. The default law (D326) centres it on the knob and swings `+/- 128 amt`: the same top, a bottom `128 amt` semitones lower, twice the excursion.

The Dual Gates scan that picked scale 1.0 ([dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md) s3) scaled a centred swing, which moves the top and the bottom together; it did not try the unipolar range, which has the same top as scale 1.0.

## In the engine

Opt-in `--synth-lfo-unipolar` (`SynthLayer::fw_lfo_unipolar`, `synth/fw_lfo_output.rs`). It only acts where the firmware LFO law already does (strip chain, cutoff destination). Default unchanged.

## Not covered

- The LLE does not carry the LFO phase from PNO core 1 to core 2 (the output stands still unless the phase is written), so no running LFO was heard.
- The other destinations (pitch, Osc Ctrl) use other words; their range is not traced.
- No hardware clip was scored with the flag: the Dual Gates video is not in this environment.

## Follow-ups

- Score `--synth-lfo-unipolar` on the Dual Gates clip and `filter_bank` before any default flip (D22, owner).
