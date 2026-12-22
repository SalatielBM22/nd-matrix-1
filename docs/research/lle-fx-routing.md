# What reaches the FX cores: routing from the SPORT DMA descriptors (D482, opt-in)

- **Checked:** 2026-12-22, OS v1.66, base `main` at `37940c5` plus PR #1035 (D455), bean `ns4-lle4`.
- **Sources (local, never committed):** the DSP images (`{PNO,ORG,FX}/core1_l2.bin` and SRAM), the factory bank (`.npno`, `.nsmp4` entries), ARM0 images with per-program EEPROM. Listing and descriptor readings cited from [lle-fx-stage-install](lle-fx-stage-install.md) rounds 30 and 41, [oq36-pno-fx-transfer](oq36-pno-fx-transfer.md).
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
| Kept as before | `smp -> fx1` serial frames at `0xC0234`; `fx1 -> host` | ASSUMED (SMP base, `piano-receiver-scale.md` s1) |
| Dropped | `sy -> fx1`, `pno1`/`org`/`pno2 -> fx1` frame routes, `fx1 -> fx2`, `fx2 -> host` | SY has no known receiver |

## 3. What reaches what (14,000 ticks, note 60 velocity 100, one run each)

Host peak / RMS; `--keep-boot-ports --volume 127`, `--fx-reverb off` unless said otherwise.

| Program (bank A to D) | `assumed` | `firmware` | Source that arrives | Tag |
|---|---|---|---|---|
| B3 Old Forest (organ) | 0.00884 / 0.00209 | 0.04495 / 0.00972 | PNO core 2 block 2, FX core 1 | EMPIRICAL |
| Vintage Vox J3 | silent | 0.01060 / 0.00177 | same | EMPIRICAL |
| Farfisa II | 0.01730 / 0.00370 | 0.03510 / 0.00750 | same | EMPIRICAL |
| Smooth Lead (synth) | silent | 0.03071 / 0.00751 | same | EMPIRICAL |
| Organ Pipe Mix | silent | silent | no tone chip output | EMPIRICAL |
| Grand piano, `--library` EGrand 3 Sml (no `--fx-reverb` effect on it) | 0.001336 / 0.000014 | 0.001336 / 0.000014, host hash equal | SMP serial port (unchanged path) | EMPIRICAL |
| Mellotron, `--sample` 3 Violins (no `--fx-reverb`) | 0.03655 / 0.00769 | silent | SY, which the firmware wiring does not route | EMPIRICAL |

In no run did ORG core 1, ORG core 2 or FX core 2 receive a non-zero word, and FX core 2 returned nothing (layer B and the ORG transmit buffers stayed zero). The FX core 2 path is wired and unit-tested but **not exercised by real audio**.

**Where the PNO core 2 audio lands** (B3, 6,000 ticks, `--probe`):

| FX core 1 address | Strip offset | Result | Agrees with |
|---|---|---|---|
| `0xC0224`, 4 words | `+0x68` (block 2 words 24..27) | peak 0.238955 | round 41: ungated input, the only one that made the Vox host sound |
| `0xC04A8`, 4 words | input stage copy | same samples | round 41 listing (`+0x68 -> 0xC04A8`) |
| `0xC0230`, 2 words | `+0x74` (words 36, 37) | non-zero from tick 1, not audio floats | round 30: clock pair at `+0x74` |
| `0xC0458`, `0xC0460` | gated buses 0, 1 | zero | |

The last two agreements were not used to build the wiring, so they support PNO core 2 = block `+0x50` (EMPIRICAL). **Consequence:** the organ and synth audio takes the ungated input, not the gated buses. `--fx-reverb 3` then gives the same host hash as `off` (`922b6b0e77dd0ba2`): the reverb of D455 never receives the signal. The +10.6 dB tail of D455 belongs to the assumed routing.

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

## Implications

- Default off: the engine and its digests are unchanged. `firmware` is the better oracle for what PNO core 2 feeds the FX chip; it is not yet a complete one (samples silent, piano on an assumed port, no ORG audio, FX core 2 untested).
- The level and spectrum of the firmware route were not compared with a hardware or native reference.

## Follow-ups

- Why the ORG cores transmit nothing for Organ Pipe Mix (they get no key phase words, round 29 of [lle-fx-stage-install](lle-fx-stage-install.md)).
- Who consumes the SY frame (words 0..5) on the instrument; until then samples need the default routing.
- How many frames an FX pass takes (OQ89): the input stage copies 4 words of the 8-word ungated and SMP chunks per pass.
- Why the ungated audio gets no program reverb here: whether a send stage should move it to the gated buses.
