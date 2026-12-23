# What reaches the FX cores: routing from the SPORT DMA descriptors (D482, D1106, opt-in)

- **Checked:** 2026-12-22, OS v1.66, base `main` at `37940c5` plus PR #1035 (D455), bean `ns4-lle4`.
- **Sources (local, never committed):** the DSP images (`{PNO,ORG,FX}/core1_l2.bin` and SRAM), the factory bank (`.npno`, `.nsmp4` entries), ARM0 images with per-program EEPROM. Listing and descriptor readings cited from [lle-fx-stage-install](lle-fx-stage-install.md) rounds 30 and 41, [oq36-pno-fx-transfer](oq36-pno-fx-transfer.md).
- **Update 2026-12-22 (D1106):** base `main` at `52cb3c39`. The SY frame and the whole SMP unit are wired (sections 5, 6); sections 3, 7, 8 are remeasured or new.
- **Question:** which tone chip audio reaches which FX core word through the firmware's own DMA descriptors, and what does the LLE engine hear with that wiring?

Tags: **VERIFIED** = reproduced from the images or by a test below, **EMPIRICAL** = measured in this harness, **ASSUMED** = reading or choice.

## 1. What the descriptors say

| Item | Finding | Tag |
|---|---|---|
| Strip transmitters | Exactly three 2D transmit sets: PNO core 2, ORG core 1, ORG core 2 (X = 2, Y = 40: wire order is memory word 0, 40, 1, 41, ...) | VERIFIED (descriptors) |
| Strip receivers | Three 2D receive rings on FX: strip offsets `0x00`, `0x28`, `0x50` of `0xC01BC` / `0xB003C`. Even wire words go to FX core 1, odd words to FX core 2, same `DM` offset | VERIFIED (descriptors) |
| Net effect | A transmitter's memory words `0..39` land in its FX core 1 block, words `40..79` in the same block of FX core 2 | VERIFIED (descriptors, `a_transmit_half_is_split_over_the_two_fx_cores_only_when_the_wiring_is_on`) |
| PNO core 1 | Writes into PNO core 2's buffers through the `0x0A2xxxxx` window, not to FX | VERIFIED ([oq36](oq36-pno-fx-transfer.md)) |
| Pairing | PNO core 2 = block `+0x50`; ORG core 1 = `+0x00`; ORG core 2 = `+0x28` | PNO: EMPIRICAL (s3). ORG: ASSUMED order |
| FX core 2 output | Output pointer `DM(0xC03D7) = 0x0A0B00C8` is FX core 1 `DM(0xB00C8)` = strip `+0x8C`. No transmit descriptor uses it | VERIFIED pointer and descriptors, ASSUMED timing |
| Host | The DAC transmit ring belongs to FX core 1 (`0xC0430` / `0xC0440`) | VERIFIED (descriptors) |

Two earlier statements do not hold: "no receive list of core 2 covers its strip" ([vox-fxcore2-return](vox-fxcore2-return.md); the 2D split covers it) and the assumption of `runner/strip_tx.rs` that one transmitter fills 80 contiguous words of FX core 1. The `fx1 -> fx2` route of `load::default_routes` writes `DM(0xC0180)` of FX core 2, which is one of its **transmit** buffers.

**Check on the images.** `tests/fw_route_descriptors.rs` prints every descriptor of the three L2 images and asserts the table above (skips without the images):

```bash
NS4_LLE_DIR=DIR cargo test -p nord-lle --test fw_route_descriptors -- --nocapture
```

Output on v1.66, 2D strip units and the DAC ring only (`x`, `y`, words per unit):

```text
PNO TX core 2 DM(0xb0000) x=2 y=40 words=80 2D    (and 0xc0000)
ORG TX core 1 DM(0xb0000) x=2 y=40 words=80 2D    (and 0xc0000)
ORG TX core 2 DM(0xb0000) x=2 y=40 words=80 2D    (and 0xc0000)
FX  RX core 1 DM(0xc01bc) x=2 y=40 words=80 2D    (pong 0xb003c)
FX  RX core 1 DM(0xc01e4) x=2 y=40 words=80 2D    (pong 0xb0064)
FX  RX core 1 DM(0xc020c) x=2 y=40 words=80 2D    (pong 0xb008c)
FX  TX core 1 DM(0xc0430) x=16 y=1 words=16       (and 0xc0440, DAC)
FX  TX core 2 DM(0xc0180) x=12 y=1 words=12
plan org1 -> block 0 at 0xc01bc / 0xb003c
plan org2 -> block 1 at 0xc01e4 / 0xb0064
plan pno2 -> block 2 at 0xc020c / 0xb008c
```

The plan is refused when the images differ: transmitter count per core, X = 2 / Y = 40, block spacing `0x28`, word count and split.

## 2. What the wiring does (`--fx-routing firmware`, `nord_lle::fw_route`)

| Step | Behaviour | Tag |
|---|---|---|
| Plan | Parsed from the images' L2 descriptor tables at start-up; a missing ring is an error | VERIFIED |
| Before each FX core 1 pass | Each source's last changed transmit half is copied into the receive half FX core 1 reads (`DM(0xC02C5)`), split over both cores | ASSUMED timing |
| After the PNO core 1 pass | Its window writes are delivered to PNO core 2 | VERIFIED path, ASSUMED timing |
| After the FX core 2 pass | 8 words at its output pointer go to the same strip offset of FX core 1 | ASSUMED timing |
| Before each synth core pass | The SY frame goes into the core's receive ring (section 5) | VERIFIED rings, ASSUMED timing |
| Before each FX core 1 pass | Two SMP units go into the SMP receive slots of both FX cores (section 6) | VERIFIED slots, ASSUMED timing |
| Kept as before | `fx1 -> host` | |
| Dropped | `sy`, `smp`, `pno1`, `org` and `pno2 -> fx1` frame routes, `fx1 -> fx2`, `fx2 -> host` | |

## 3. What reaches what (14,000 ticks, note 60 velocity 100, one run each)

Host peak / RMS; `--keep-boot-ports --volume 127`, `--fx-reverb off` unless said otherwise.

| Program (bank A to D) | `assumed` | `firmware` | Source that arrives | Tag |
|---|---|---|---|---|
| B3 Old Forest (organ) | 0.00884 / 0.00209 | 0.04495 / 0.00972 | PNO core 2 block 2, FX core 1 | EMPIRICAL |
| Vintage Vox J3 (D482 run) | silent | 0.01060 / 0.00177 | same | EMPIRICAL |
| Farfisa II | 0.01730 / 0.00370 | 0.03510 / 0.00750 | same | EMPIRICAL |
| Smooth Lead (synth) | silent | 0.03071 / 0.00751 | same | EMPIRICAL |
| Organ Pipe Mix, `--sample` 3 Violins | 0.01590 / 0.00335 | 0.01131 / 0.00357 (was silent) | SY, through PNO core 2 | EMPIRICAL |
| Mellotron, `--sample` 3 Violins | 0.03655 / 0.00769 | 0.00726 / 0.00097 (was silent) | same | EMPIRICAL |
| Acoustic Guitar, `--sample` 3 Violins (stand-in) | 0.04735 / 0.00996 | 0.01161 / 0.00152 (was silent) | same | EMPIRICAL |
| Oo Pad Whl, `--sample` 3 Violins (stand-in) | silent | 0.00319 / 0.00103 (0.00316 before) | PNO core 2 | EMPIRICAL |
| Studio Grand program, `--library` EGrand 3 Sml, layer A | 0.00230 / 0.000024 | 0.00117 / 0.000013 | SMP unit words 0..1 | EMPIRICAL |
| Ballad Layer Whl, `--library` EGrand 3 Sml on layer B | silent | 0.00040 / 0.000004 | SMP unit words 2..3 | EMPIRICAL |

"was" is the same run with a binary built from `main` at `52cb3c39`. The `--sample` runs use no `--fx-reverb` (the engine refuses the pair). Levels differ between the two routes and neither was compared with hardware.

**Organ Pipe Mix has no organ layer on.** Both organ layers of the program are disabled; it is three synth layers in Sample mode. It was silent because no sample was bound and the SY frame had no receiver. The ORG cores are synth voice cores 2 and 3 (same voice code as PNO core 2, 16 voices each): with 44 held notes on the Mellotron program (6,000 ticks) the strip peaks were PNO core 2 0.307, ORG core 1 0.648, ORG core 2 0.624 (EMPIRICAL). The tonewheel B3, Vox and Farfisa audio comes from PNO core 2's strip. The Pipe organ models do the same, from PNO core 1 (table below).

Organ layer of three factory programs, with `section_enable_i` (global bits `284..286`) rewritten to organ only (`4`) or synth only (`1`) in a local copy (12,000 ticks, one note, `--fx-reverb off`; peaks; EMPIRICAL):

| Program (model) | Organ only: PNO core 1 out | Organ only: PNO core 2 strip block into FX core 1 | Synth only: PNO core 1 out |
|---|---|---|---|
| Cathedral Pipes (Pipe2) | 0.0880 | 0.0876 | 0 |
| Rehearsal Pipes (Pipe1) | 0.1683 | 0.1683 | 0 |
| 90s Organ (Pipe1) | 0.0206 | 0.0206 | 0 |

`org1` and `org2` delivered zero in the organ-only runs.

**Where the PNO core 2 audio lands** (B3, 6,000 ticks, `--probe`):

| FX core 1 address | Strip offset | Result | Agrees with |
|---|---|---|---|
| `0xC0224`, 4 words | `+0x68` (block 2 words 24..27) | peak 0.238955 | round 41: ungated input, the only one that made the Vox host sound |
| `0xC04A8`, 4 words | input stage copy | same samples | round 41 listing (`+0x68 -> 0xC04A8`) |
| `0xC0230`, 2 words | `+0x74` (words 36, 37) | non-zero from tick 1, not audio floats | round 30: clock pair at `+0x74` |
| `0xC0458`, `0xC0460` | gated buses 0, 1 | zero | |

The last two agreements were not used to build the wiring, so they support PNO core 2 = block `+0x50` (EMPIRICAL). Where the audio lands depends on the program (section 8).

## 4. Reproduce

`DIR` is an image directory (`nord_lle::load`) with an EEPROM of the program; the L2 tables come from `tools/ns4_dsp_ldr.py <image> --sram OUT`.

```bash
cargo run --release -p nord-tools --bin lle_engine_run -- --dir DIR --ticks 14000 --runs 1 --note-on 2000:60:100 --note-off 5000:60 --keep-boot-ports --volume 127 --fx-reverb off --fx-routing firmware
```

```bash
cargo run --release -p nord-tools --bin lle_engine_run -- --dir DIR --ticks 6000 --runs 1 --note-on 2000:60:100 --keep-boot-ports --volume 127 --fx-reverb off --fx-routing firmware --probe fx1:0xc0224:4 --probe fx1:0xc0230:2 --probe fx1:0xc04a8:4
```

```bash
cargo test --release -p nord-lle --lib fw_route
```

**Default unchanged:** with `--fx-routing assumed` (the default), these total digests were equal for binaries built from `4a78d2f` and from the change (part and node digests too; EMPIRICAL, local images):

| Program | Digest, before and after | Host peak / RMS |
|---|---|---|
| B3 Old Forest | `5ed8a5eafe5f8ad2` | 0.008843 / 0.002087 |
| Smooth Lead | `a595f61d8f3e6388` | 0 / 0 |
| Farfisa II | `abb11c4a26c8f7a4` | 0.017304 / 0.003699 |

Without images, `tests/default_digest.rs` pins the host samples of the default wiring on synthetic chips to the value the same test gave on `origin/main` (`4b834b7`).

**Synth.** Smooth Lead is silent under `assumed` and audible under `firmware` without `--synth-tap`: the voice is already in PNO core 2's transmit buffer (EMPIRICAL, one program). This is a lead for OQ70.

## 5. The SY frame goes to the three synth cores

### 5.1 Descriptors

| Item | Finding | Tag |
|---|---|---|
| SY transmit | Six channels of 40 words at slices 0 to 5 of the frames `DM(0x932CA)` and `DM(0x933BA)` | VERIFIED (chip memory at start-up, `sy::check_tx`) |
| Receivers | PNO core 2, ORG core 1 and ORG core 2 each hold one 80 word 1D receive ring at `DM(0xB0078)` / `DM(0xC0078)` | VERIFIED (`fw_route_descriptors`) |
| Unit | A core's ring takes two slices, one word of each in turn: plain sample, then the packed form (sign flag, value shifted by one) its voice code unpacks | VERIFIED (voice code reads 4 words per voice), EMPIRICAL (values) |

### 5.2 Which voice goes where

A six note chord used SY words 0, 2, 4, 6, 8, 10 and PNO core 2 voice commands 0 to 5. With 44 held notes, PNO core 2 and ORG core 1 got 16 voice commands each and ORG core 2 got 12; SY word `0x50` first became non-zero with the 17th note and word `0xA0` with the 33rd. So voice `v` of core `c` is at frame word `80 c + 2 v` (EMPIRICAL, one program). Words 2 to 5 are voices 1 and 2, not synth layers B and C: the premise of [sample-sy-slots](sample-sy-slots.md) and of the `NS4_LLE_SY_LAYERS` ports does not hold.

**Timing (ASSUMED).** The harness does not move `DM(0x93590)`, so one of the two SY frames of a bus tick reaches the ring, in both halves. In the Mellotron run the strongest spectral peaks of the two routes coincide (525, 788, 1052, 2367 Hz). Since 2026-12-22 the SY runs one interrupt per pass and each interrupt renders two frames, so the ring gets the whole SY stream and nothing is dropped; the paragraph above describes `--legacy-sy-two-isrs` ([sy-pitch-sport3](sy-pitch-sport3.md) s8).

## 6. The SMP unit is split over both FX cores

The SMP sends 20 words per interrupt (`DM(0xB2000)` / `0xB2014`). The FX receive ring of that port is eight 10 word descriptors alternating between the cores: `0xC0234` (core 1), `0xC0234` (core 2), `0xC023E` (core 1), `0xC023E` (core 2), then the same at `0xB00B4` / `0xB00BE` (VERIFIED, `smp::rx_slots`). So words 0..9 of a unit are FX core 1's, words 10..19 FX core 2's, and a ring half holds two units.

| Words | Content | Tag |
|---|---|---|
| 0, 1 | Piano layer A | EMPIRICAL |
| 2, 3 | Piano layer B (`--library-layer B`: FX core 1 `0xC0478`, peak 0.0063) | EMPIRICAL |
| 10..13 | FX core 2's pairs; zero in every run | VERIFIED address, content unseen |

The `assumed` port taps words 0..1 only and writes four successive frames of it over `0xC0234..` and `0xC023E..`. Two consequences (EMPIRICAL): a layer B piano is silent, and a layer A piano also reaches FX core 1's layer B input (`0xC0478` peak 0.0059 with no layer B). The first firmware slot (`0xC0470`) peaks the same on both routes (0.007394 and 0.007395).

**Timing (ASSUMED).** The harness runs four SMP interrupts per FX pass and a ring half holds two units, so units 0 and 2 of the pass are delivered. That keeps the frames the assumed port gave layer A. It is part of OQ89.

## 7. FX core 2 carries the effects after a program change

Each sound layer has two FX units in the ARM, one on each FX core ([fx-contexts](fx-contexts.md): synth and piano units use state rows `0..4` on core 1 and `5..9` on core 2). Runs that never change program put no non-zero word into FX core 2: the programs above and 12 more factory programs (three with all synth layers on, six with organ layer B on, three with both piano layers on; three notes, 10,000 ticks, `--library` and `--sample` bound).

A MIDI Program Change after a note has played (`--pc TICK:PROGRAM`, here reloading the stored program) makes the ARM send the effect words to FX core 2, and the next note plays through it. Smooth Lead, `--fx-reverb off`, unless noted:

| Run | ARM words to FX core 2 after boot | FX core 2 output peak | Status |
|---|---|---|---|
| Note at tick 2,000, no program change | none | 0 | EMPIRICAL |
| Note at tick 2,000, `--pc 6000:0`, note at 16,000 | yes | 0.1986 (into FX core 1, and in the host) | EMPIRICAL |
| `--pc 6000:0` with no earlier note (12,000 ticks) | none (FX core 1 gets them) | not measured | EMPIRICAL |

With the switch, the second note's tone strip words go to FX core 2 (`org1` block 0, peak 0.44) and its output returns through `fx2 -> fx1`; the host level of that note is close to the run without a switch (window RMS 0.0127 to 0.0130 against 0.0122 to 0.0132). No wiring change was needed.

The same three notes and switch (26,000 ticks, one stored program each):

| FX core 2 output | Programs |
|---|---|
| Non-zero | Smooth Lead, Oo Pad Whl, 12dB Sweep, 4 Osc Funk Bass, Aeon Pad Whl, J3 Open Sky, NS4 Palette, Shoreline Whl |
| Zero | Farfisa II, Vintage Vox J3, Organ Pipe Mix (silent: no `--sample`), B3 Chords n Solo, B3 Jazz Split, B3 Old Forest, B3 Praise Split, B3 Shade, B3 Bassline |

So the programs with a non-zero output are synth and piano programs. The organ programs stayed silent on FX core 2; on B3 Old Forest the message dump also shows no word sent to it (the organ units are rows `10, 11`, not paired the same way). Reading the second unit set as the way the instrument keeps the old sound ringing during a program change is ASSUMED. Not checked: a switch between two different stored programs (the harness image holds one), and which core a second switch leaves the next note on.

Reproduce:

```bash
target/release/lle_engine_run --dir <lead dir> --ticks 26000 --keep-boot-ports --volume 127 \
  --fx-routing firmware --fx-reverb off --note-on 2000:60:100 --note-off 4000:60 \
  --pc 6000:0 --note-on 16000:64:100
```

## 8. Program reverb and the input a program uses

Probes (6,000 ticks, `firmware`): B3 lands only in the ungated chunk (`0xC0224` to `0xC04A8`); Smooth Lead and Mellotron land in the layer A chunk (`0xC020C`) and the gated bus `0xC0458`. The earlier statement that synth audio takes the ungated input was wrong.

| Run (24,000 ticks) | `--fx-reverb off` | `--fx-reverb 3` |
|---|---|---|
| Smooth Lead host digest part | `76ef937fe51665c2`, RMS 0.005803 | `6c5f5276cd2caaa2`, RMS 0.006303 |
| B3 Old Forest host digest part | `177d6b5b0da3939e` | the same |

So the reverb of D455 does receive gated audio. It does not receive the ungated audio: FX core 1 reads `0xC04A8` / `0xC04B0` at `0x244D02` / `0x244D46` into a separate filter block (coefficients at `0xC2862` / `0xC286A`), which was not identified as a reverb send. The organ does not need that path: its reverb runs upstream, on PNO core 1 (below).

**Why `--fx-reverb` does not change the organ.** The organ units (`L3`, `L9`, state rows `10, 11`) live in PNO core 1, not on the FX chip ([lle-program-reverb](lle-program-reverb.md) s6, [fx-reverb-leslie](fx-reverb-leslie.md): context `0xB0F28`). In the B3 Old Forest message dumps the ARM writes 40 distinct words to PNO core 1 `0xB0F00..0xB0FFF` with the option off, and `--fx-reverb 3` adds no word to PNO core 1: every extra word goes to FX core 1 (EMPIRICAL, 8,000 ticks). So the option installs reverb on the synth and piano buses only.

**The organ reverb runs on PNO core 1 in the harness, and the program controls it.** Organ-only copies of two factory programs (`section_enable_i` = 4), the organ reverb enable rewritten locally, one note released at tick 7,000 of 24,000, `--fx-routing firmware --fx-reverb off`. Host RMS in dB over a tenth of the render starting at 40, 50, 60 and 80 % of it (EMPIRICAL):

| Program (Spring, amount) | Reverb | 40 % | 50 % | 60 % | 80 % |
|---|---|---:|---:|---:|---:|
| B3 Old Forest (0.622) | on | -48.7 | -53.0 | -56.9 | -65.7 |
| B3 Old Forest | off | -167.0 | -211.5 | -239.7 | -240.0 |
| Vintage Vox J3 (0.244) | on | -81.5 | -85.2 | -87.6 | -91.7 |
| Vintage Vox J3 | off | -89.4 | -106.2 | -124.1 | -240.0 |

On B3 Old Forest, amount 127 also removes the dry attack, and type Cathedral gives a longer tail. The enable is bit 371 of the organ layer block's FX chain, which starts at file byte 173 of the `.ns4p` (`tools/ns4_inspect.py`, `decode_fx_payload`). How close this reverb is to the instrument's was not compared.

## Implications

- Default off: the engine and its default digests are unchanged. `firmware` now carries organ, synth, sample and piano audio to FX core 1. It is not a complete oracle: FX core 2 runs only after a program change (s7), `--fx-reverb` does not reach the organ (its reverb is the program's, on PNO core 1, s8), and the SY and SMP timing drops half of their frames.
- Levels and spectra of the firmware route were not compared with a hardware or native reference. A native against LLE effect comparison should use gated programs (synth, sample) first.

## Follow-ups

- A switch between two different stored programs, and which core later switches use (s7).
- Frames per FX pass and the SY / SMP interrupt rate (OQ89).
- Compare the PNO core 1 organ reverb with the instrument (s8).
