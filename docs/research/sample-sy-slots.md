# SAMPLE programs with a silent SY ring: the voice writes another output slot (2026-12-07)

- **Correction (2026-12-22, D1106):** SY frame words 2..5 are voice slots 1 and 2 of the first synth core, not layers B and C, and the frame goes to the synth cores, not to FX ([lle-fx-routing](lle-fx-routing.md) section 5). Read the layer statements below with this in mind.
- **Checked:** 2026-12-07, OS v1.66, base `main` at PR 875, bean `ns4-ciwx`.
- **Sources (local, never committed):** `bank0_CODE.bin`, `bank0_SRAM.bin`, `target/oled/eeprom.bin` or `eeprom.bin` of `C:/tmp/lledir3`, SY image `C:/tmp/lledir3/SY/core1_sram.bin`, PNO core 2 image, the factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (stand-in sample), the 7 programs from `factory_programs/`. Tools: `tools/arm_dsp_live.py` (live ARM + SHARC, as `tools/program_rank_chain.py`), `tools/arm_dsp_capture.py one` (ARM message log with the sender pc), `ns4 inspect --json`, `tools/program_expect.py`, new `tools/sy_slot_census.py`, new `sharc-live --sy-slots`. Data: [sample-sy-slots.csv](data/sample-sy-slots.csv) (numbers only).
- **Question:** ([chain-tap-census](chain-tap-census.md) cause 2, [follow-ups](chain-tap-census-followups.md)) why does the SY ring stay 0 for Oo Pad Whl, Hangar Choir, Pillow Fight, Helium Whl, Bell Strings, Glass Pad and Unclocked Pad although the voice starts, and would the firmware sound them?

Tags: **VERIFIED** = reproduced by a command or test below, **EMPIRICAL** = measured in this harness, **ASSUMED** = reading.

## 1. Short answer

| Program | Sample layer(s) | Frame word the ARM gives voice 0 (`DM(0x92433)`) | SY ring, default tap | SY ring, `slots` tap | Cause |
|---|---|---|---|---|---|
| Oo Pad Whl | B | 2 | 0 (0 ticks) | 1,625 ticks, peak 0.05394 | tap reads layer A only |
| Hangar Choir | B | 2 | 0 | 1,625, 0.05394 | same |
| Pillow Fight | B, C | 2 | 0 | 1,627, 0.10788 (two voices) | same |
| Helium Whl | B | 2 | 0 | 1,623, 0.07062 | same |
| Bell Strings | C | 4 | 0 | 1,625, 0.05394 | same (layer C) |
| Glass Pad | B | 2 | 0 | 1,623, 0.07014 | same |
| Unclocked Pad | B | none (no voice in 16,200 ticks) | 0 | 0 | different: no voice starts, see s4 |
| Acoustic Guitar (control) | A | 0 | 1,625, 0.05394 | 1,625, 0.05394 | tap unchanged |

**Six of the seven are a tap gap, not a missing voice.** The voice starts and plays (`go` 1 or 2, voice 0 playing at tick 901 to 905, the same timeline as Acoustic Guitar). The SY adds its output to the frame at word `rec+0x33`, and the ARM sets that word to two per synth layer: 0 for layer A, 2 for layer B, 4 for layer C. The chain tap (`live_sy.rs`, `DM(0x93590)` frame) reads words 0 and 1 only. All six programs have **no sample on layer A**.

## 2. Evidence

| Check | Result | Tag |
|---|---|---|
| Voice start words of Oo Pad Whl against Acoustic Guitar (`SY0.script` of both runs, same stand-in sample) | identical except `DM(0x92433)` 2 against 0 and `DM(0x9219E)` bit 0 (`0x04000001` against `0x04000000`) | EMPIRICAL |
| Sender of `DM(0x92433)` | ARM pc `0xC01E18A4` for all three programs (`arm_dsp_capture.py one`, phases k36, k60, k84 alike); values 2, 0, 4 for Oo Pad Whl, Acoustic Guitar, Bell Strings | EMPIRICAL |
| Rule | the value is `2 x layer index` of the sample layer: Acoustic Guitar sample on A (0), Oo Pad Whl on B (2), Bell Strings on C (4); the other five programs have their sample on B (Hangar Choir B and C, Pillow Fight B and C: first voice is B) and send 2 | EMPIRICAL (3 programs read, 7 consistent) |
| Correction 2026-12-22 | the value counts enabled layers: a lone B or C Sample voice gets 0 ([sample-layers-bc-lle-vs-core](sample-layers-bc-lle-vs-core.md) s5.1, one-note cases); the word is a voice position, not a layer bus ([lle-fx-routing](lle-fx-routing.md) s5) | EMPIRICAL |
| Where the frame words land | per-word peak of both ping-pong frames `0x932CA`, `0x934AA` over the run (temporary probe, removed): Oo Pad Whl writes words 2 and 3 only (peak 0.05394), Acoustic Guitar words 0 and 1 only (same 0.05394) | EMPIRICAL |
| The accumulation form | `frame[M4] = frame[M4] + gain * taps`, `M4 = rec+0x33` | VERIFIED ([sy-smp-audio](sy-smp-audio.md) s5, oracle runs) |
| The tap | `SyModel::frame` pushes `[DM(at), DM(at + 1)]`, `at = DM(0x93590)` or `0x932CA`; with `--sy-slots 3` it sums words 0, 2, 4 and 1, 3, 5 | VERIFIED (`sy_slots` tests, `the_sy_frame_tap_reads_layer_a_only_unless_slots_are_asked_for`) |
| Rerun with the `slots` tap | 6 of 6 programs reach the ring; the control is bit identical to the default tap | EMPIRICAL (table above) |
| Voice gate, key range, bound sample | not the cause: the voice gate (D143) passes (voice 0 playing at tick 901 to 905), `program_expect.py` marks the synth audible at key 60 for all seven (mask 112, 48), the stand-in sample is bound by the loader in all runs | EMPIRICAL |
| Programs affected in the whole bank | `tools/sy_slot_census.py` over `ns4 inspect --json`: 111 of 384 programs have an enabled sample layer in scene I; **97 have one on layer A, 14 have none on A** (the 7 above and NS4 Palette, Gradient Whl, Vintage Str Whl, Piano Str Pad, Vista Layer Whl, J3 Split Special, B3 Meditation II, which another engine's tap represented); **53 of the 97 also have a sample on B or C that the default tap leaves out** | EMPIRICAL (rule of the table above; `tools/sy_slot_census.py` with tests) |

Slot meaning (ASSUMED, reading): the synth has an FX chain per layer (`fx_a`, `fx_b`, `fx_c` in the program), so one stereo pair per layer is the natural input of those chains. The listing writes a 0xF0 word frame (120 stereo slots cleared per ISR); only the first six words are used by the sample voices run here.

## 3. Would the firmware sound them?

Yes at the SY frame, **not verified at the DAC.** The ARM and the SY image are the firmware's own; the voice is prepared, played and written into the frame by the SY code. What is not shown: (a) who consumes words 2 to 5 downstream (the DMA that sends the frame; the FX or mix DSP) and whether it adds them to the layer's chain, (b) the level at the output: the harness binds one stand-in sample (`Carina Accordion 1`) to every sample layer, so all rows show the same peak 0.05394 (`-25.4 dBFS` host scale) and say nothing about each program's own sample or the native levels of the census (-12.9 to -43 dBFS), (c) any hardware recording.

The Rust LLE has the same gap: `SyNode` (`runner/audio_bus_sy.rs`) takes the SY frame words 0 and 1 as its "2 out", so a layer B or C sample voice is on no bus there (open, bean `ns4-n14d`: route the layer pairs to the chains, needs (a)).

## 4. Unclocked Pad: no voice at all

Unclocked Pad has two layers with an arpeggiator on: layer A (analog, 162 bpm, mode 1) and layer B, the sample layer, at 16 bpm with rate raw 1 (`ns4 inspect --json`, `arp_bpm`, `arp_rate_raw`). The run with 1,500 hold ticks and the arp hold of the census (15,000 ticks) sends 290 SY messages and no voice start (`prepare` 0, `go` 0). The arpeggiator of layer B only sounds from its first step, which at 16 bpm lies far behind the 15,000 ticks (0.75 s at 20.2 passes per ms). A 120,000 tick hold (about 6 s) was started and had not finished when this note was written, so the voice is unconfirmed (bean ns4-9qat). This is the arp-hold effect of cause 5 of the census, not the slot rule: its voice would also use frame word 2.

## 5. What changed in the code (opt-in, defaults unchanged)

| Item | Where |
|---|---|
| `sharc-live --sy-slots N` (1..8, default 1 = the old tap) sums N stereo pairs of the SY frame | `crates/nord-sharc/src/runner/sy_slots.rs`, `SyModel::sy_slots`, `bin/sharc_live.rs` |
| Chip spec token `slots` (`SY:0=sy=IMAGE=slots`, also with `epchain`) passes `--sy-slots 3` | `tools/arm_dsp_route.py` |
| `tools/sy_slot_census.py` lists the affected programs | with `tools/tests/test_sy_slot_census.py` |

`tools/program_rank_chain.py` keeps the default tap, so the committed census numbers do not move; add `=slots` to the SY chip spec to rank with the layer pairs. The sum of three slots is not level calibrated: it is a presence tap, as the 64 saturated rows of the census already were.

## Implications and follow-ups

- Cause 2 of [chain-tap-census](chain-tap-census.md) is a tap gap for six programs; the SY ring of the census is a layer A tap. 14 programs have no sample on A, 53 more have layer B or C samples that no tap sees.
- Bean `ns4-n14d` (consumer & opt-in LLE route):
  - **SY TX DMA (`SY/core1_sram.bin`, `0x1C0F68..0x1C1090`, VERIFIED):** 6 SPORT TX DMA channels (`CPSP` `0x443`, `0x447`, `0xC43`, `0xC47`, `0xC4B`, `0xC4F`; ping-pong TCBs `0x93592..0x935C1`) send consecutive 40-word (`0x28`) slices of the `0xF0`-word frame (`0x932CA` / `0x933BA`). SPORT0A (`DM(0x443)`, TCBs `0x935B5`/`0x935B9`) carries words 0..5 (layers A, B, C); vector 20 (`0x1C058C`) reads `DM(0x443)` and flips `DM(0x93590)`.
  - **FX Core 1 input (`FX/core1_sram.bin`, `0x121394..0x121694`, VERIFIED):** the input stage sums the three 2D receive blocks (`0xC01BC`, `0xC01E4`, `0xC020C`; SPORT1A/1B/2A in `FX/core1_l2.bin`) at offsets `+0x00/+0x28/+0x50` into `DM(0xC0458)` (layer A), `+0x08/+0x30/+0x58` into `DM(0xC0460)` (layer B), and `+0x10/+0x38/+0x60` into `DM(0xC0468)` (layer C), feeding synth rows 17..19. (`SPORT0B` at `0xC0270`/`0xC0298` is not read by FX1 or FX2 code.)
  - **Opt-in LLE bus route:** `lle_system::enable_sy_layer_routes` / `NS4_LLE_SY_LAYERS=1` (default off) routes `SyNode` words 2..3 and 4..5 via `PortRoute` to `CoreNode` ports `LAYER_B_FX_PORT` (`base + 0x08`) and `LAYER_C_FX_PORT` (`base + 0x10`).
- **Measured (2026-12-17):** [lle-sy-layers-measured](lle-sy-layers-measured.md): `lle_engine_run --sample` binds a layer B/C sample; with the flag off 5 of 6 programs are digital silence, with it Glass Pad and Pillow Fight reach FX1 at the level of one stand-in voice, three others only at a program independent 0.000421. Native comparison not decided (no piano, stand-in sample).
- Bean `ns4-9qat`: Unclocked Pad, run with a hold longer than the layer B arp step (or force the arp off) to confirm the voice and its frame word 2.
- The level census of the SAMPLE programs needs the program's own sample behind the voice (flash mount, [ffs-mount](ffs-mount.md)), not the stand-in.

## Reproduce

```bash
cargo build --release -p nord-sharc --bin sharc-live
# default tap, then the slots tap (per program, 1,500 hold ticks; Unclocked Pad: --key-ticks 15000)
uv run --with unicorn --with capstone python tools/arm_dsp_live.py $C/bank0_CODE.bin $C/bank0_SRAM.bin \
  --eeprom EEPROM --program "factory_programs/Program/Bank A/Oo Pad Whl.ns4p" --live target/release/sharc-live \
  --poll-advance 64 --ns4b BACKUP --out run.json --chip "PNO:2=org=PNO2.bin=0xC1F89:8:1" \
  --chip "SY:0=sy=SY.bin=slots" --sy-timeline --return-path --key-ticks 1500
# the sender of DM(0x92433)
uv run --with unicorn python tools/arm_dsp_capture.py one $C/bank0_CODE.bin $C/bank0_SRAM.bin --eeprom EEPROM --out OUT --ns4b BACKUP PROGRAM
python tools/sy_slot_census.py --programs factory_programs/Program --ns4 target/release/ns4
```
