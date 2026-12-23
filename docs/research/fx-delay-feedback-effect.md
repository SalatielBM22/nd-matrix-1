# Where the delay feedback effect (`kDlyFbFxType`) runs

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image, the `sharc-fx` oracle. Only derived numbers are committed. Builds on [fx-dsp-map](fx-dsp-map.md) s4 and [fx-chain-install](fx-chain-install.md).
- **Question:** the engine runs the feedback effect on the repeats only. What does the firmware run it on?

## 1. The delay unit installs two stage records

Synth unit 0, `kDlyFbFxType` set, then `kDlyEnable` on (`fx_enable.Rig.set`). A record holds routine, input buffer, state and link; the walker's pointer `I1` is the record address plus `0x20`.

| Type | Record 1 (`DM 0xB63EE`) | Record 2 (`DM 0xB63F6`) | Record 2 state |
|---|---|---|---|
| 0 Off | delay `0x1208AF`, input `0xC0458` | `0x123798` (Mod 2 chorus), input `0xC0458` | `0xC23F4` |
| 2 Ensemble | same | `0x1243EF`, input `0xC0458` | `0xC226E` |
| 4 Vibe | same | `0x124562`, input `0xC0458` | `0xC2368` |
| 6 Chorus | same | `0x123798`, input `0xC0458` | `0xC23F4` |
| 8 Flam | same | `0x123A3E`, input `0xC0458` | `0xC261A` |
| 10 Space | same | `0x123C0F`, input `0xC0458` | `0xC2660` |

Record 1 links to record 2 (`0xB63F1 = 0xB6416`), record 2 to `0xB62EE`. VERIFIED (run). The second record is installed for type Off too.

## 2. The walker runs them in series

Both records written into the image as above (record 2 with a marker input `0xC0460` and the null stub), run from the per-stage preamble:

```bash
target/release/sharc-fx core1_sram.bin --call 0x1218C3 --until 0x125346 --max 4000 \
  --set I1=0xB640E --set M0=0 --set M1=1 --set M2=2 --set M8=0 --set M9=1 \
  --poke 0xB63EE=0x1208AF --poke 0xB63EF=0xC0458 --poke 0xB63F0=0xC1D0A --poke 0xB63F1=0xB6416 \
  --poke 0xB63F6=0x125346 --poke 0xB63F7=0xC0460 --poke 0xB63F8=0xC23F4 --dump 0xB62B4:1
```

The delay routine runs, then the second record is called with its own input (`DM 0xB62B4 = 0xC0460`) after 444 steps. VERIFIED (run). So the walker does follow the delay record to the effect record.

## 3. What that means, and what is open

Each stage rewrites its input buffer in place, and the delay writes dry plus repeats. With both records on `0xC0458`, the effect routine therefore receives the dry signal as well as the repeats. This is **not** what the engine does (effect on the repeats, inside the loop).

- **Not decoded:** whether the words of the effect's state keep the dry part out (for example a send from the delay context instead of the bus sample). Until then nothing is ported.
- The delay's feedback all-pass words also change with the type (`c[-0xB]`, `c[-0xA]` of the delay context differ for Ensemble and Chorus; Flam also changes `c[-0x1A]`).
- Factory use: 65 programs, of which Chorus 21, Space 22, Vibe 11, Flam 11, Ensemble 6 (per type; a program can appear in more than one row) ([data/fx-usage-census.csv](data/fx-usage-census.csv)).

## Update 2026-12-22

[fx-delay-chorus](fx-delay-chorus.md) answers follow-up 1 for `CHOR`: the stage is the Mod 2 chorus and it processes the dry signal too. It is ported as an opt-in. `SPACE` ([fx-delay-space](fx-delay-space.md)) and `VIBE` ([fx-delay-vibe](fx-delay-vibe.md)) take the dry signal too and are ported the same way, as is `FLAM` ([fx-delay-flam](fx-delay-flam.md)).

## Implications

- No code change. The engine's feedback effects stay as they are (ASSUMED).

## Follow-ups

1. Run the walker with the chorus words of type 6 and an impulse, and compare dry and repeats at the output.
2. A hardware recording of a single short note with a Space or Vibe feedback effect would show at once whether the first, dry note is coloured.
