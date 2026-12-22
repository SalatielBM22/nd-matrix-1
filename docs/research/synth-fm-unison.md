# Unison on FM and Sample sounds

- **Checked:** 2026-12-22
- **Sources (local, never committed):** ARM image v1.66 in the Unicorn harness; factory programs `Clean Marimba AT` (FM) and `1905 Orchestra` (Sample) with the layer A Unison field (`.ns4p` layer base + 306) set to 0..3; `tools/arm_dsp_capture.py one`.
- **Question:** OQ80: how does the firmware play Unison on FM and on Samples?

## FM

Only words of the three played keys' voice records change (stride `0x32`, the first at `DM(0xC167A)`).

| Words (first record) | Unison 0 | 1 | 2 | 3 | Tag |
|---|---|---|---|---|---|
| Ratios `0xC167A..B` (cents) | 0, 0 | +2, -2 | +4, -4 | +6, -6 | VERIFIED (run) |
| Ratios `0xC167C..D` (cents) | 0, 0 | 0, 0 | -1.32, +1.33 | -2, +2 | VERIFIED (run) |
| Pan `0xC168A..D` | 1, 0, 1, 0 | 0.92388 ×2, 0.38268 ×2 | same | same | VERIFIED (run) |
| Pan `0xC168E..91` | 0 | 0 | 0.92388 ×2, 0.38268 ×2 | same | VERIFIED (run) |
| Level `0xC16AA..B` | 0.25 | 0.25 | 0.176777 | 0.176777 | VERIFIED (run) |

The ratio words equal `synth_tables::UNISON_VOICES` bit for bit, so FM uses the analog pairs: 2 voices at level 1, 4 at levels 2 and 3. Words `0xC16BC..C3` also change (1 to 0.707107); their meaning is not known.

## Samples

The message stream of the Sample program is identical for Unison 0..3 (15,211 messages each). This does not show that Samples ignore Unison: whether the harness has the sample bound, and whether the DSP handles it on its own, were not checked. No conclusion.

## Implications

- `--synth-fm-unison` (`SynthLayer::fm_unison`, `synth/fm_unison.rs`): detuned, panned copies with the per-voice level above. Default unchanged (FM ignores Unison).
- ASSUMED in it: the copies are copies of the two-operator placeholder; side assignment and start phases are the analog ones; the captured FM stage (`fw_fm_voice`) ignores the flag.

## Follow-ups

- Unison in the firmware FM stage (`synth/fw_fm`).
- Samples: capture with a bound sample, or read the sample voice allocation.
