# Why the LLE renders no synth voice for Boxxx, and the opt-in stand-ins

- **Checked:** 2026-12-20
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked` ARM image and DSP SRAM images; factory program A:28 "Boxxx" and variants built with `ns4 convert` (`noarp`, `noarpA`, `arpA`); `lle_engine_run` with the options below. Background: [golden-audio](golden-audio.md) s6 to s8, [sy-dsp-map](sy-dsp-map.md), [synth-e2e-oracle-vs-native](synth-e2e-oracle-vs-native.md) s4, [pump-clock-writer](pump-clock-writer.md), [dsp-to-arm-return](dsp-to-arm-return.md), [lle-engine-run](lle-engine-run.md).
- **Question:** Why do the `lle_golden` lanes `pno-key` and `sy-key` stay silent for A:28 Boxxx (synth + electric piano, no sample oscillator), and can the LLE be made to output the synth layer?

## Result (summary)

Two separate gaps, both outside the DSP code:

| # | Gap | Evidence | Tag |
|---|---|---|---|
| 1 | **Boxxx never sends a key word to PNO core 2.** All three synth layers have the arpeggiator on. The arp is driven by the Master Clock position through the one-word SPI read `0xC0011B60(handle, comm, byte_addr, &out)` (PNO core 1 `DM(0xB0164..0xB016A)`). `DspReturn` hooks only `spi_read4`, `spi_read2` and `spi_transfer`, so this read hits the raw SPI RAM model and the position never advances. Position updater `0xC023DE74`: 1000 to 1500 calls in 6000 ticks; pattern player `0xC023B3EC`: 3 calls; listener and key handler: 0. | `--arm-count`, `--return-log`, `--arm-peek` | EMPIRICAL (run) |
| 2 | **No mix reaches a lane.** A synth voice ends in the channel records `DM(0xC1F89 + 0x36*c)`, c = 0..7. No ARM word installs a mix or output stage, so the bus tap `Lane{set:2,pair:0}` reads silence even after the key word arrives. | `--probe pno2:0xC1F89:...` shows the record non-zero (peak 0.26) while every host stage stays 0 | EMPIRICAL (run) |

Without the arp (`noarp` variants, or Smooth Lead) the key word reaches pno2 at pass 1357 and the voice record goes non-zero at tick 1502; gap 2 alone then keeps the host at 0.

## Stand-ins (all opt-in, defaults unchanged)

| Option | What it does | Tag |
|---|---|---|
| `--master-clock` | Hooks `0xC0011B60` (`Hook::DspReadWord`) and copies PNO core 1 `DM(0xB0164,0xB0166,0xB0168,0xB016A)` into the ARM return shadow every tick. With it the player runs, the listener fires and the synth key handler `0xC01EC690` runs; a pno2 key word arrives at pass 5428 (about 4500 ticks after key-on). The addresses are VERIFIED (pump-clock-writer s1); the per-tick shadow copy replaces a live return layer (ASSUMED); `0xC0011B60` is a v1.66 literal (ASSUMED for other OS versions). | ASSUMED stand-in |
| `--synth-tap` | Adds the moved channel records to the pno2/org2 output frames (`audio_bus_voice.rs`). Base, stride and channel count are VERIFIED (synth-e2e-oracle-vs-native s4); the 2:1 averaging decimation, unity gain (no layer gain, pan or FX; the firmware applies layer gain in FX1, see D343) and "unmoved record means idle" are ASSUMED. | ASSUMED stand-in |
| `--probe NODE:ADDR:COUNT`, `--arm-peek`, `--arm-count`, `--return-log N` | Read-only measurement helpers. | tooling |

## Measured levels (26,000 ticks, key on at 1500, off at 24000, `--master-clock --synth-tap`)

| Program | pno2 tap out peak / rms | host peak (dBFS), rms (dBFS) |
|---|---|---|
| Boxxx, all layers, arp (the real program) | 1.789 / 0.271 | 0.0755 (-22.4), 0.01145 (-38.8) |
| all layers, arp off | 0.754 / 0.207 | 0.0318 (-29.9), 0.00872 (-41.2) |
| layer A only, arp | 0.2524 / 0.0661 | 0.010651 (-39.5), 0.00279 (-51.1) |
| layer A only, held, arp off | 0.2524 / 0.0876 | 0.010651 (-39.5), 0.00369 (-48.7) |

All EMPIRICAL, one run each. The host peak is non-zero with a held key and with the arp, which meets the done criterion through the stand-ins.

## Caveats

- **Layer A level.** The tap carries no layer gain (level squared, D87), pan or FX gain; the FX1 stage gain tap to host is about 0.0422 (-27.5 dB). The numbers are not comparable with the oracle -30.6 dBFS or the hardware about -8 dBFS. **Corrected 2026-12-20 ([lle-synth-layer-gain-path](lle-synth-layer-gain-path.md), D343):** the layer gain is applied after the tap by the firmware FX1 (the -27.5 dB is the layer gain 0.278 times the FX1 stage 0.1513), and there is no layer pan; the spectrum gap came from a boot log captured on a blank EEPROM (the program's cutoff and envelope words were absent); with `arm_bulk_tables.py capture --eeprom` layer A peaks at 40 Hz.
- **Layer A is not the 35 Hz thump.** The raw record spectrum (86.8 kHz stream, `noarpA`, 12,000 ticks): peak 0.261, rms 0.105; 0 to 60 Hz -26.1 dB, 60 to 120 Hz -26.6 dB, 120 to 400 Hz -19.2 dB, 400 to 2000 Hz -11.8 dB, 2 to 8 kHz -5.9 dB, 8 to 43 kHz -1.8 dB; spectral peak 1735 Hz. The Ladder24 cutoff (35 Hz, resonance 0.85) does not shape this voice: the filter and envelope words may never be delivered (the earlier oracle note also found the envelope chain at image defaults), and aliasing from the unfiltered 2:1 decimation is not ruled out.
- Records sometimes read peak 1.0 (saturation not excluded). The probe samples once per tick, which is coarse.
- Which channel belongs to which layer in the full run is not resolved.

## Implications

- The silence of `pno-key` and `sy-key` on Boxxx is a missing ARM-side input (the live return of the Master Clock position) plus a missing output stage, not a DSP fault. The first point where the chain stops is the unhooked `0xC0011B60` read.
- A real fix needs a live return layer for the SPI position read (not a per-tick shadow copy) and the real mix, gain and pan stages (`0xB0000..` lanes).

## Follow-ups

- Find why the layer A cutoff and envelope do not shape the voice (words not delivered).
- Live return layer for `0xC0011B60`; check the v1.68 address.
- Install or model the real mix/gain/pan stage and drop `--synth-tap`.
- Map record channels to layers; check the peak 1.0 saturation.
