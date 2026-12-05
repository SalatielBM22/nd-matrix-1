# Piano layer level law: handler, sender and FX gain words run end to end

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (OS v1.66), the settled ARM emulator snapshot (`target/settled.snap`), `tools/arm_piano_layer_chain.py` (new), [piano-bus-convention](piano-bus-convention.md) s3, [piano-receiver-scale](piano-receiver-scale.md) s5.2 and s6.2, [synth-layer-level-law](synth-layer-level-law.md).
- **Question:** Does the piano layer level word that the handler `0xC011A7A4` stores reach the DSP gains unchanged, and does the engine's fader (default and squared) equal the firmware at every level (OQ20, D22 criterion 2)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Result

| Item | Result | Tag |
|---|---|---|
| Chain | Edit event (id `0xB7` layer A, `0xB8` layer B) -> handler `0xC011A7A4` stores `(v / 127)^2` -> tail call to the **real** sender `0xC023195C(mixer, layer, slot)` on the real mixer object `[0xC055D720]` of the settled emulator -> two DSP messages. Earlier runs stubbed the sender (`tools/arm_layer_level.py`); this one reads the words the firmware sends | VERIFIED (run) |
| Words sent, Reverb GLOBAL off (default) | Layer A: FX core 1, `DM(0xC2893)` and `DM(0xC2894)`. Layer B: FX core 2, `DM(0xC2802)` and `DM(0xC2803)`. Both words equal `(v / 127)^2` in float32 for v = 0, 1, 2, 10, 32, 63, 64, 100, 126, 127 (max relative difference below 1e-6); v = 0 sends the sentinel `-0.05` | VERIFIED (run, 20 of 20) |
| Words sent, Reverb GLOBAL on | Same law times the scale cell 2.5: layer A `DM(0xC27CC/D)`, layer B `DM(0xC273B/C)`, v = 127 sends 2.5, v = 100 sends 1.55, v = 0 sends `-0.125` | VERIFIED (run, 20 of 20) |
| What the DSP does with the word | FX consumer `g = max((1 - c) t + c s, 0)` (one-pole, `c` = 0.99, state `s`), multiplying the lane pairs of the SMP stream, so the steady gain is `max(t, 0)` and the negative sentinel mutes ([piano-receiver-scale](piano-receiver-scale.md) s5.2, listing `0x1A5B..0x1A86`) | VERIFIED (listing) |
| Native core | `layer_gain(v / 127, true) = (v / 127)^2` equals the firmware word (clamped at 0 for the sentinel) at all ten levels, tolerance 1e-6; the linear fader differs by -5.9 dB at v = 64 | VERIFIED (test `piano/layer_chain.rs::the_native_fader_equals_the_firmware_word_at_every_traced_level`) |
| Engine default level | Layer level 127 gives the word 1.0 and the engine gain 1.0 (the default of every program), so the program defaults are unchanged | VERIFIED (run, same table) |

Command and output (40 lines; first and last rows of each block):

```text
uv run --with unicorn --with capstone python tools/arm_piano_layer_chain.py \
    target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
reverb_global 0 piano A v=  0: FX core 1 words ['0xc2893', '0xc2894'] sent [-0.05] expected -0.0500000 native 0.0000000 ok
reverb_global 0 piano A v= 64: FX core 1 words ['0xc2893', '0xc2894'] sent [0.2539525] expected 0.2539525 native 0.2539525 ok
reverb_global 0 piano A v=100: FX core 1 words ['0xc2893', '0xc2894'] sent [0.6200012] expected 0.6200012 native 0.6200012 ok
reverb_global 0 piano A v=127: FX core 1 words ['0xc2893', '0xc2894'] sent [1.0] expected 1.0000000 native 1.0000000 ok
reverb_global 0 piano B v= 64: FX core 2 words ['0xc2802', '0xc2803'] sent [0.2539525] expected 0.2539525 native 0.2539525 ok
reverb_global 1 piano A v=127: FX core 1 words ['0xc27cc', '0xc27cd'] sent [2.5] expected 2.5000000 native 2.5000000 ok
reverb_global 1 piano B v=127: FX core 2 words ['0xc273b', '0xc273c'] sent [2.5] expected 2.5000000 native 2.5000000 ok
... 40 of 40 ok, exit status 0
```

(The tool prints `native` as `(v / 127)^2` times the cell; the engine itself applies no cell, see s3.) The Reverb GLOBAL flag is the byte `[mixer + layer + 0x5B8]`, one per layer (a first run that set only layer A's byte showed layer B mismatches with the flag on; the tool now writes each layer's byte).

## 2. Engine effect of the flip

Engine path (`Stage4Engine` at the defaults, held note, RMS of level 64 / 127 against level 1.0, `piano/layer_chain.rs::a_default_engine_follows_the_squared_fader`): ratio **0.5039 (-5.95 dB) before, 0.2540 (-11.9 dB) after**, the firmware word is 0.2540. Programs whose piano fader is 127 are unchanged. `render_hash` / `golden_render` (release, Windows): only the `engine` segment moved (the full-engine segment plays a piano layer below 127): peak 0.976085 to 0.888116 (-0.82 dB), RMS 0.211421 to 0.201167 (-0.43 dB); the `synth`, `organ`, `piano` and `fx` segments are bit-identical.

## 3. Not covered

- **Reverb GLOBAL on:** the firmware multiplies the piano word by 2.5 (+8.0 dB, cell 5, the layer joins the reverb-after-fader path). The engine applies no such cell; with a global reverb the native piano is 8 dB under the firmware's FX gain word. What the 2.5 compensates downstream (a reverb input scale in the same FX unit) is not traced, so it is not modelled and not claimed.
- **Level words at the table level other than the two piano rows:** layer words of `slot >= 2` rows (ext layers) are not run here.
- No hardware clip has a piano fader below 127 ([piano-receiver-scale](piano-receiver-scale.md) s7), so no recording can show the effect either way; the evidence is the firmware run.

## Implications

- The piano layer fader of the firmware is `(v / 127)^2` at the DSP gain word (a mute below 1e-7), the same law as the synth (D87) and the organ; the engine default is now the same (D281).
- The D22 criterion that blocked the flip (D29: "word-to-voice-gain path not traced") is answered: the word is a FX bus gain of the SMP stream, not an SMP record write.

## Follow-ups

1. The 2.5 scale cell with Reverb GLOBAL on (OQ20): find the FX reverb input scale that pairs with it before modelling a cell.
2. A clip with a piano fader below 127 would confirm the audible effect (none in the set).
