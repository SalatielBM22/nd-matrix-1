# Keybed link and key sender of the host firmware (audit row A02)

Checked: 2026-11-28.

Sources: `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (OS v1.66, local only); `.reference/785351857-Nord-Stage-Service-Manual-v1-1.pdf` (the original Nord Stage manual, rev. 1.1; the file `pdf-nord-stage-3-service-manual-overview_compress.pdf` has the same size and text, so no Stage 3 or Stage 4 manual is local); [keydown-paths](keydown-paths.md), [piano-sound-load](piano-sound-load.md), [lle-engine-run](lle-engine-run.md), [org-system-run](org-system-run.md), [arm-dsp-protocol](arm-dsp-protocol.md); tools `tools/arm_keybed_link.py` (new), `cargo run --release -p nord-tools --bin arm-keybed-link` (new).

Question: what does the link between the keybed and the main CPU look like, which of it is read from the firmware, and does the emulator's input (UART2 MIDI bytes pushed at once) change the ARM-to-DSP messages compared with what the hardware sends?

## 1. Result

1. **UART2 is a MIDI-rate UART with a full MIDI parser; no keybed route was found.** The firmware sets UART2 up with divisor 456 and 8N1 (baud 31250 only if the 228 MHz clock holds, ASSUMED A1) and the only consumer of its ring is a complete MIDI parser (running status, real-time bytes, sysex, channel messages). There is exactly one receive UART on this board; the UART1 branch of the same driver is not set up.
2. **No code path was found that reads the keybed.** The scan of the panel window (`0x60000010/20`) is the 98-bit button matrix and the five encoders; the second ISR group (`0x800013F8`, `0x80001500`) unpacks the board strap byte `0x62004005` and GPIO bank 1 bits 5 and 6 into option flags. No keybed route was found on UART2 or in the panel scan (absence of a route in the image, not proof). The service manual of the original Nord Stage says the keybeds connect through two 20-pole ribbon cables straight to the main board, with a calibration memory card on the keybed; the Stage 4 firmware has the matching "Keyboard Error: Not Calibrated / Invalid Calibration / Storage Rd, Wr Failure" popups. Which peripheral the ribbons end in, and the code that turns contact timings into velocity, are **not identified**.
3. **The 126 / 907 (Python) against 42 (Rust) message difference is not a keybed-link effect.** In this session's run a MIDI note-on, note-off, sustain, sostenuto, soft and aftertouch produce **no** ARM-to-DSP message in either input mode; only CC 11 does (12 words). The piano key handler stops at `[core + 4] == 0` ([keydown-paths](keydown-paths.md) s4: the sound object is never bound while the sample load is stubbed), so no velocity word exists to compare. The Python captures probably ran with organ and synth zones enabled (`arm_zones.enable_sections`), which the Rust boot does not do (ASSUMED cause of the difference; not re-run).
4. **Pacing the bytes at the MIDI baud rate (divisor VERIFIED, baud ASSUMED) changes only timing.** Same 15,323 messages, same words in the same order (digest `0xfaa751c475e4df30`), arrival 0 to 20 ticks later; the architectural state hash differs, as it must.

## 2. VERIFIED facts (with the check)

Check command for every row marked `tool`: `python -I tools/arm_keybed_link.py target/fw_unpacked/bank0_CODE.bin` (decodes the instructions with capstone, prints derived numbers only).

| # | Fact | Where | Check | Tag |
|---|---|---|---|---|
| F1 | UART2 set-up: divisor latch `DLL = 0xC8`, `DLH = 1` (divisor 456), `FCR = 7` (FIFO on, both FIFOs cleared, receive trigger 1 byte), `LCR = 3` (8 data bits, no parity, 1 stop: 10 bits per byte), receive enabled; the driver clears `RBR` once at the end | `0xC0067820..0xC00678A8` (stores at `0xC0067840`, `0xC006784C`, `0xC0067858`, `0xC0067874`, dummy `RBR` read `0xC006788C`), irq 61 (`0x3D`) | `tool`: prints `divisor 456`, `fcr 7`, `lcr 3`, `bits_per_char 10`; the Rust run counts `RBR` reads 32 for 32 script bytes | VERIFIED |
| F2 | The UART1 branch of the same constructor stores the same divisor and frame (irq 53, `0x35`); only one branch runs on this board (UART2: 10 stores in the boot, UART1: none) | `0xC00678AC..0xC0067938`; [oled-strings-vs-firmware](oled-strings-vs-firmware.md) store table | disassembly; earlier run | VERIFIED |
| F3 | The UART2 receive ISR copies every byte the `LSR` bit 0 offers into the ring (`head = (head + 1) % size`), drops the byte when the ring is full, and loops until `LSR` bit 0 clears. One call therefore drains a whole FIFO | `0x80000434..0x80000490` | capstone listing of `bank0_SRAM.bin` from offset `0x434`; run: ring `(4096, 3, 0)` after `90 3C 64` ([keydown-paths](keydown-paths.md) s2) | ASSUMED (hand-read disassembly, no automated check; a tool check would upgrade it) |
| F4 | The ring consumer `0xC008D448` is a full MIDI parser: reads up to `[this + 0x28]` (0x100) bytes per call; status byte table of data-byte counts at `0xC02A086C + 0x254`; running status kept in `[this + 0x19]` and the count reloaded after each message; real-time bytes `0xF8..0xFF` through a jump table; `0xF0` sysex collected into a buffer until `0xF7`; channel messages `0x80..0xE0` dispatched to the sink object (vtable `0xC02A0B48`: slot 0 note-on, `+4` note-off, `+8` polyphonic pressure, `+0xC` control change, `+0x18` pitch bend) | `0xC008D448..0xC008DB5C` | disassembly | ASSUMED (hand-read disassembly, no automated check; a tool check would upgrade it) |
| F5 | **Note-on with velocity 0 is forwarded as note-off with release velocity `0x40`**; a `0x80` note-off forwards the byte it received as the release velocity; note-on forwards the velocity byte unchanged (no curve in the parser) | `0xC008DA20..0xC008DA44`, `0xC008D858..0xC008D874` | `tool`: `note_on_zero_velocity {'note_off_slot': 4, 'release_velocity': 64}` | VERIFIED |
| F6 | Pitch bend is `(data1 \| data2 << 7) - 0x2000`, channel pressure goes to its own handler (`0xC008DA44`); polyphonic pressure (`0xA0`) reaches the sink | `0xC008D6A4..0xC008D6C4`, `0xC008D5E4` | disassembly | ASSUMED (hand-read disassembly, no automated check; a tool check would upgrade it) |
| F7 | Keybed calibration strings exist: popup title "Keyboard Error" with `Storage Wr Protected`, `Not Calibrated`, `Unsupported Version`, `Invalid Calibration`, `Storage Rd Failure`, `Storage Wr Failure` (table `0xC05298A4`); `Fatar SL`, `Keyboard Curve` | first occurrences `0xC0529698` ("Keyboard Error", a title and its message share one newline-joined string, e.g. "Keyboard Error" + `\n` + "Not Calibrated"; the popup string cited earlier is `0xC0529710`), `0xC0529710..0xC05297CF`, `0xC02C2310`, `0xC02C21B0` | `tool`: `keyboard_strings` | VERIFIED (strings), what reads them: open |
| F8 | The panel scan (`0xC05298D8` table, strobe `0x60000015`, ports `0x60000010/20`) has 98 key bits and 10 encoder bits; the strap ISR (`0x800013F8`) reads `0x62004005` and one halfword with mask `0x60` (GPIO bank 1) and fills option flags at `0x8000C020 + 0x14F..0x167` | `tools/arm_keys.py`, `0x800013F8..0x800014BC` | disassembly of `bank0_SRAM.bin`, the GPIO address from [dsp-to-arm-return](dsp-to-arm-return.md) row 7; the earlier labels "panel and keybed scan" in [dsp-to-arm-return](dsp-to-arm-return.md) row 7 are corrected here | ASSUMED (hand-read disassembly, no automated check; a tool check would upgrade it) |
| F9 | Original Nord Stage manual rev. 1.1: keyboard connectors P1 and P2 (two 20-pole ribbons 24144 long / 24145 short), aftertouch strip P5 (4 poles), keybed calibration memory card on P9 (6-pole Picoflex, 24C EEPROM 23401) that "belongs to the keybed", control pedal A/D on panel board 1, stage model by jumper P7 ("wrong scaling on the keyboard" otherwise) | Hardware section, Appendix 1 | `pdftotext -layout` of the PDF | VERIFIED for the original Stage; ASSUMED for the Stage 4 (no Stage 4 manual local) |

## 3. ASSUMED and open

| # | Item | Why plausible / what settles it |
|---|---|---|
| A1 | UART clock = 228 MHz, so the divisor gives exactly 31250 baud (`228e6 / (16 * 456)`). A 187.5 MHz clock would give 25,700, which is no MIDI rate; the exact result is the evidence | Read the PLL0 multiplier store of the boot; scope on the MIDI line |
| A2 | UART2 is the MIDI DIN input (and the transmit side of the MIDI out) | The only UART set up, MIDI baud, full parser with sysex and real-time handling, channel gating by `Edt_Sys_kMIDIGlobal`. A keybed MCU speaking MIDI to the same UART cannot be excluded by the image alone. Settles it: a scope on the DIN input pin and the keybed ribbon during a key press |
| A3 | The keybed is scanned by the main CPU through memory-mapped hardware (the Stage 4 board has the same two-ribbon, calibration-card layout as the original Stage) | Needs the Stage 4 board photo of the ribbon connectors and the code that reads the calibration storage (F7 strings) |
| A4 | Key velocity is a transit time between two contacts (the "Keyboard Curve" setting and the calibration card point to a time-to-velocity map); release velocity likewise | [hardware-architecture](hardware-architecture.md) s3.4 says so (`ASSUMED` there too); the firmware routine is not found |
| A5 | CC 64 / 66 / 67 / 11 as the pedal numbers of `nord_core::lle_io::Pedal` | Only CC 11 changed any DSP word in the run (s4); the firmware answers with 12 words, 2 on comm 1 and 10 on comm 0 (values `0x00193200` and `0x3F480000` = 100/128 as a float). Whether the real pedal jacks reach the same code as MIDI CC 11 is open Update 2026-12-05 ([pedals-firmware](pedals-firmware.md) s2): CC 64 / 66 / 67 are VERIFIED pedal events of the firmware's MIDI controller dispatch (`0xC0085780`, subtypes 0 / 1 / 2, plus CC 114 as subtype 3) and act on the piano voices once a sound is bound; CC 11 is the control-pedal DSP words. The jack path is not observable in the harness |
| A6 | Half-pedal: the firmware takes CC 64 as a value, not a switch | The sink's CC handler is not decoded; no DSP word changed for 127, 64, 0 because no piano sound is bound Update 2026-12-05 ([pedals-firmware](pedals-firmware.md) s3): with a piano bound the firmware acts on CC 64 only for the exact values 0, 64 (half) and 127 (full); every other value is ignored |

## 4. The experiment (counters only, no clock)

`cargo run --release -p nord-tools --bin arm-keybed-link -- target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin target/oled/eeprom.bin` boots ARM0 three times (ticks of 200,000 instructions, the engine's convention, A01 untouched) and runs 1,900 ticks of one fixed script (first input at tick 800): note-on 60 v100, note-off 60 release 64, sustain 127 / 64 / 0, sostenuto, soft, CC 11 = 100, channel pressure 40, note-on 64 v100, note-on 64 v0. Modes: `instant` (default, today) and `paced` (one byte per 7.68 ticks: 24,000 ticks/s, 31250 baud, 10 bits per byte, integer schedule `UartPacer`, one interrupt per byte).

| Run | Messages | From tick 800 | Digest (order, no ticks) | `RBR` reads | Instructions |
|---|---|---|---|---|---|
| no input | 15,311 | 15 (five idle bursts of 3 words, ticks 852, 1104, 1356, 1608, 1860) | `0xe44e1f37eff5b7f6` | | |
| `instant` | 15,323 | 27 | `0xfaa751c475e4df30` | 32 of 32 | 614,213,215 |
| `paced` | 15,323 | 27 | `0xfaa751c475e4df30` | 32 of 32 | 614,213,530 |

Figures are for the per-address poll default of D270 (`arm-keybed-link` after PR 737). Before it, with the legacy poll breaker, the same run gave no input `0x33eae0cb165850e2`, both timings `0x2725342a5dcaa13c`, 614,418,428 / 614,418,919 instructions and `RBR` reads 33 of 32 (the driver's dummy read, counted from the boot); the structure (12 words at CC 11, equal words in both timings, tick shift 0 to 20) was the same ([arm-poll-census](arm-poll-census.md)).

- Input adds exactly **12 messages**, all at the CC 11 (tick 1,450): `instant` at tick 1,454, `paced` at tick 1,474 (the last byte of the 3-byte message arrives at tick 1,473). Words: path 2 comm 1 `0x28384630` / `0x28384670` and path 2 comm 0 `0x28B05D30..0x28B05FB0` pairs, values `0x00193200` and `0x3F480000`.
- Note on / off, pedals 64, 66, 67 (value 127, 64, 0) and aftertouch add **no** message in either mode.
- `instant` against `paced`: counts equal, words and order equal, tick shift `(0, 20)` (the load phase shifts 0, the CC 11 burst 20). The state hash differs (`0x9f2842cb9a1a93ae` against `0xada815a81262ed44`), as the interrupts arrive at other instants.

So the ARM-to-DSP velocity word and the pedal words **do not differ** between the modes **in this setup**; the setup cannot show a velocity word at all (s1 item 3). Re-run when the piano sound binds ([piano-sound-load](piano-sound-load.md)) or with the zones enabled.

## 5. What the emulator injects against what the hardware sends

| Aspect | Emulator today | Hardware (known) | Can it change a DSP message? |
|---|---|---|---|
| Byte timing | all bytes of a message at once, one interrupt | one byte per 320 us (7.68 ticks), one interrupt per byte (F1, FIFO trigger 1) | Timing only (s4); `paced` mode models it |
| Burst of messages (8 keys) | back to back in one tick | each message 23 ticks at least; 8 notes take 184 ticks | Ordering inside the firmware queues; not exercised without a bound sound |
| Note-on velocity | host velocity, unchanged | a keybed gives a transit time; F5: the parser passes MIDI velocity unchanged, so the keybed path must produce its own value and curve ("Keyboard Curve", `Edt_Sys_kMIDIVelCurve` is the MIDI-input curve) | Yes, in principle: MIDI notes may take another curve than keybed notes. Not measurable here |
| Release velocity | `lle_io` `NoteOff.velocity` (0 from a host without release velocity) sent as `0x80 n 0`; `uart::note_off` sends 0 | `0x90 n 0` becomes release velocity `0x40` (F5); a real key gives a measured value | Yes if the piano damper or release sample reads it; the host default 0 is not what a note-on-zero sender or most MIDI keyboards send (64) |
| Pedals | CC 64 / 66 / 67 / 11 through the MIDI parser | jacks: control pedal A/D on a panel board (manual, F9), sustain / switch pedals through other hardware; the firmware names `Kbd_Sustain`, `Kbd_Sostenuto`, `Kbd_Soft` signals | Unknown: MIDI CC and a jack may reach the same signal or not |
| Half-pedal | CC 64 value passes through | A5/A6 open | Unknown |
| Aftertouch | channel pressure `0xD0` | strip sensor P5 (F9), A/D | Unknown |
| CS2 "present" `0x80`, pressed key 0 | `panel.rs`, `arm_keys.py` | panel scan only (F8): not the keybed | No; these tags describe the panel, not A02 |

## Implications

- The `ASSUMED` tag of the "keybed link" in `uart.rs` and `input.rs` was a mislabel: the verified object is a MIDI receive path. The tags now say that.
- The 126 / 907 against 42 messages cannot be closed by the link. The blocker is the sound-object bind (A02 stays open for the keybed itself; the blocker row moves to [keydown-paths](keydown-paths.md) s4 and `ns4-lla2`'s follow-up).
- Anything that needs the keybed's own signals (velocity transit time, release, per-key weights) needs a capture of the real hardware (`docs/OPEN-QUESTIONS.md` OQ19 text).

## Follow-ups

1. Find the reader of the calibration storage (F7 error codes): it names the peripheral of the keybed link.
2. Re-run `arm-keybed-link` with a bound piano sound ([piano-sound-load](piano-sound-load.md)) or the zones enabled; compare the velocity word per mode and per velocity.
3. Decode the sink's CC handler (`+0xC` of the sink vtable) for CC 64 / 66 / 67 / 11 and whether `Kbd_Sustain` takes a value.
4. Hardware capture list: `docs/OPEN-QUESTIONS.md`.
