# LLE live I/O (engine-neutral half of `ns4-lle6`)

Status: v1.2, 2026-11-28 (adds the plugin bridge; review follow-ups). Code: `crates/nord-core/src/lle_io/`, `crates/nord-plugin/src/lle_bridge/`. Epic `ns4-lle1`, bean `ns4-lle6`.

Everything the future `LleEngine` (`ns4-lle5`) needs to be played and watched, with no dependency on ARM0 (`ns4-lle2`) or SHARC (`ns4-lle3`). Wiring into ARM0 input queues stays in `ns4-lle6` after `ns4-lle5`.

## Data flow

```
MIDI callback / GUI --midi_bytes / panel_edit--> LleEvent --EventProducer--> ring --EventConsumer--> LleInput::drain --> LleEngine (later: ARM0 queues)
GUI <--TelemetryReader::read-- seqlock <--TelemetryWriter::publish-- LleTelemetry::fill_telemetry <-- LleEngine (OLED RAM, LEDs)
```

`lle_io::link(capacity)` builds both ends once (the only allocation); all hot calls are allocation- and lock-free.

## Modules

| File | Content |
|---|---|
| `ring.rs` | `channel::<T: Wire>(cap)`: wait-free SPSC ring, slots `[AtomicU64; 2]` (no `unsafe`), `Producer::push` returns `false` and counts a drop when full (the newest event is lost, even a `NoteOff`), `Consumer::pop`, `Consumer::take_new_drops` (drops since the last call). Capacity rounds up to a power of two. `Producer` / `Consumer` are `&mut self`, not `Clone`: SPSC is a compile-time property. |
| `seqlock.rs` | `SeqCell<const W>`: single-writer seqlock over `AtomicU32` words, same scheme as `engine::telemetry_cell` ([telemetry](telemetry.md)); reader retries up to 64 times and **may return `false` under load** (keep the previous snapshot, retry next frame). |
| `event/mod.rs`, `event/wire.rs` | `LleEvent` (16-byte wire form): `NoteOn/NoteOff`, `ControlChange`, `ChannelAftertouch` (channel pressure only: polyphonic aftertouch `0xA0` is not parsed by `MidiEvent::from_bytes` and is dropped), `PitchBend` (14 bit), `ProgramChange`, `Pedal{Sustain,Sostenuto,Soft,Control}`, `Panel(PanelEvent)`, `Nop`. `From<MidiEvent>` reuses `midi::MidiEvent` and turns CC 64 / 66 / 67 / 11 into `Pedal`. `PanelEvent`: `Encoder{index, delta}`, `Key{id, pressed}`, `Analog{id, value: u16}`. |
| `translate.rs` | `midi_bytes(&[u8])` (raw bytes to event), `panel_edit(PanelKind, id, value)` (GUI edit to event; `None` when a `Button` / `Encoder` id exceeds 255, so it never aliases another control), `unit_to_u16`. `PanelKind` mirrors `nord_panel::ControlKind` without a crate dependency. |
| `telemetry.rs` | `TelemetrySnapshot { oled: [[u8; 1024]; 2], leds: [u32; 16], frame, arm_ms }`; `channel()` gives a non-`Clone` `TelemetryWriter` and a `Clone` `TelemetryReader`; `read(&mut out)` fills a caller buffer. |
| `mod.rs` | `link`, traits `LleInput` (`handle_event`, bounded `drain`, at most 256 events per call; after the queue empties, `resync_after_drop` sends all-notes-off and sustain / sostenuto / soft up on 16 channels when the ring lost events) and `LleTelemetry` (`fill_telemetry`, `publish_telemetry`). |

## Provenance

| Item | Tag | Evidence |
|---|---|---|
| Two 128 x 64 OLEDs, 1024-byte framebuffer | `VERIFIED` | [arm-oled-render](research/arm-oled-render.md), `tools/arm_panel.py capture` |
| Encoder index / key id as firmware UI event ids | `VERIFIED` | `tools/arm_events.py` (`turn`), research note s15; not covered by a Rust test |
| Framebuffer layout: byte `page * 128 + x`, bit `i` = row `page * 8 + i` | `VERIFIED` | flush `0xC0076924` and the draw routines, [arm-oled-render](research/arm-oled-render.md) s2.3, `tools/arm_panel.py capture` (the Rust test only proves our accessor matches it) |
| Glass shows RAM upright | `ASSUMED` | same note s2.3; a video frame would confirm |
| CC 64 / 66 / 67 to `Pedal::Sustain` / `Sostenuto` / `Soft` | `VERIFIED` | the firmware's MIDI controller dispatch `0xC0085780` posts them as pedal event subtypes 0 / 1 / 2 and the piano voices react (`tools/arm_pedal_probe.py`, [pedals-firmware](../research/pedals-firmware.md) s2 to s5); unit test `input::tests::pedals_are_the_firmware_controller_numbers_and_values_pass_unchanged` pins the numbers |
| CC 11 to `Pedal::Control` (CC 11 is Expression in standard MIDI, named control pedal by `midi::cc`) | `VERIFIED` for the MIDI path, jack `ASSUMED` | CC 11 changes 12 to 15 DSP words (value 100/128), no piano voice write ([keybed-link](../research/keybed-link.md) s4, [pedals-firmware](../research/pedals-firmware.md) s4); whether the pedal jacks reach the same signals is OQ52 |
| Sustain depth as CC 64 values | `VERIFIED` (the firmware side) | the firmware acts only on 0, 64 and 127 ([pedals-firmware](../research/pedals-firmware.md) s3); `lle_io::Pedal` values pass through `input.rs` unchanged, so the live wiring (`ns4-lle6`) must reduce a continuous depth to those three, thresholds `ASSUMED` |
| 512 LEDs (`LED_WORDS = 16`), analog `u16` scale, `MAX_EVENTS_PER_DRAIN = 256`, 64 reader retries | `ASSUMED` | sizes only; real LED map and ADC scale come with `ns4-lle5` |

## Tests

| Test | Proves |
|---|---|
| `ring::tests::concurrent_producer_consumer_preserves_order` | 200 000 items across two threads, in order, no loss, no torn slot |
| `ring::tests::*` | FIFO, full ring rejects and counts drops, `take_new_drops` reports each loss once, wrap-around |
| `seqlock::tests::concurrent_readers_never_see_a_torn_snapshot`, `telemetry::tests::concurrent_readers_never_see_a_torn_snapshot` | 1 writer, 3 readers: every snapshot consistent |
| `event::tests::*`, `event::wire::tests::*` | wire round trip of every variant, unknown event or pedal tag to `Nop`, pedal CCs, every `MidiEvent` kind |
| `translate::tests::*` | raw MIDI, rejected system / truncated messages, panel mapping per kind, clamping, ids above 255 rejected for Button / Encoder (regression: `id as u8` aliased 277 to key 21) |
| `lle_io::tests::*` | end to end host to engine, bounded drain, one resync per ring overflow, telemetry back to host |
| `tests/no_alloc_lle_io.rs` | counting `#[global_allocator]`: 1000 rounds of translate, push, pop, publish, read make **0 allocator calls** |

## Plugin bridge (`nord-plugin/src/lle_bridge/`)

Opt-in glue between the DAW plugin and the traits above, with no LLE engine. Off by default: when off, every bridge call returns at once, so the audio path is the one without the bridge (test: byte-identical hash).

```
host MIDI (NoteEvent, sample offset) --forward_host_event--> Stamped --SPSC ring--> drain_stamped --> LleInput::handle_event_at (engine side)
moved host parameters --scan_params (once per block, offset 0)--> Stamped (PanelEvent::Analog) --^
LleTelemetry::fill_telemetry --publish_telemetry--> seqlock --poll_telemetry / telemetry_reader (editor, lock-free)
```

| Item | Behaviour |
|---|---|
| Switch | `LleBridge::from_process_settings()` in `initialize`: `engine_select::requested(&[], NS4_ENGINE, saved engine)`, the same precedence and the same saved `engine = "lle"` the Settings tab writes. Not LLE (or unknown value): `Off`. |
| Availability | LLE requested and `LleBackend::probe()` unavailable (every build today): state `Unavailable`, text `LLE engine not available in this build` (`status_text()`, logged at `initialize`), nothing forwarded, HLE keeps running. Available: `Active`, rings allocated once. |
| `Stamped` | `LleEvent` plus `offset: u32` samples into the block, packed in the 16-byte slot (event bytes 0 to 4, offset bytes 12 to 15; a test proves no event uses bytes 12 to 15). `LleInput::handle_event_at(offset, event)` (default: `handle_event`) is the new additive trait hook; `drain_stamped` and `LleInput::drain` share one loop, `lle_io::drain_with` (256 per call, `Nop` skipped, one `resync_after_drop` after a loss). |
| Forwarded | note on / off (choke as note off), CC (64 / 66 / 67 / 11 become `Pedal`), pitch bend, channel aftertouch, program change. Dropped: polyphonic aftertouch (`midi::to_core_midi_event` has no mapping), wildcard keys (note >= 128), system messages. |
| Panel / controls | Every host parameter is watched (`bind_params`, baseline = value at `initialize`); a changed normalised value becomes `Panel(Analog { id: parameter index, value: unit_to_u16 })` at offset 0. Covers editor edits and host automation. |
| Offsets | `offset` is samples from the start of the block that carried the event. The ring has **no block marker or running sample count**, so the offset alone is unambiguous only when the same callback that forwards also drains (`attach_backend` / `end_block`). A separate engine thread (`take_engine_ends()`) cannot tell which block an event belongs to: add a block-start marker or an absolute sample position to `Stamped` before using that path (follow-up for `ns4-lle5`). |
| Parameter lifetime | `bind_params(&Arc<Stage4Params>)` keeps a clone, so the watched `ParamPtr`s cannot outlive the parameters. |
| Overflow | Full ring: the newest item is rejected and counted, `overflow_count()`; `process()` never waits. |
| Backend | `attach_backend(Box<dyn LleBackendIo>)` pumps from the callback (`end_block`: drain, then publish telemetry), or `take_engine_ends()` for an engine thread. `FakeBackend` is the loopback used by the tests: logs `(offset, event)`, echoes the last event into `oled[0][..16]` / `oled[1][..4]` and held notes into LEDs. |

Provenance of the bridge items:

| Item | Tag | Evidence |
|---|---|---|
| `LOG_CAPACITY = 4096` (fake backend) | `ASSUMED` | test log size only, no hardware meaning |
| `RING_CAPACITY = 1024` | `ASSUMED` | one block of MIDI plus changed parameters is under 100 items; only bounds the worst case |
| Panel `id` = parameter index, scale `unit_to_u16` of the normalised value | `ASSUMED` | placeholder: real firmware control ids and value scales come with `ns4-lle5`; parameter order is the `param_map()` order and not a stable contract |
| Loopback mapping of `FakeBackend` | `ASSUMED` | a test convention, not firmware behaviour |

Bridge tests:

| Test | Proves |
|---|---|
| `lle_bridge::tests::*` | off by default; `engine_select` precedence (env over saved, unknown value off); unavailable state forwards nothing; order and offsets of every forwarded kind; wildcard and polyphonic pressure dropped; overflow counted and one resync; moved parameter becomes one panel event; loopback telemetry reaches the reader |
| `lle_bridge::stamped::tests::*`, `fake::tests::*` | wire round trip with offsets, no event uses the offset bytes, bounded drain, fake log and loopback |
| `tests/lle_bridge.rs` `bridge_off_is_byte_identical_to_the_path_without_it` | 2 x 48 x 128 frames of a fixed MIDI script hash to the bridge-off baseline rendered in the same process (also `GOLDEN_HASH`, recorded on `main`, checked on Linux x86_64 only: float output differs on macOS) |
| `tests/lle_bridge.rs` `requested_without_an_engine_...`, `an_active_bridge_does_not_change_the_audio_...` | same hash with the bridge unavailable or active; script offsets `[0, 37, 90, 5, 20, 20, 1, 50, 127, 0]` reach the backend in order |
| `tests/lle_bridge.rs` `a_flooded_ring_...`, `process_with_an_active_bridge_...allocates_nothing` | 64 events into 4 slots: 60 counted, `process()` returns; 300 blocks with an attached backend and telemetry polling make 0 allocator calls |

## ARM input timing (`nord-lle/src/keybed.rs`, D271, proposed)

`input::apply` hands MIDI-class events to `ArmHost::midi`. UART2 is a **MIDI-rate UART with a full MIDI parser** (divisor 456, 8N1; no keybed route was found, [keybed-link](../research/keybed-link.md)), not the keybed link. `InputMode` selects how the bytes reach it; `PacedHost<A: ArmHost>` wraps any host and forwards everything but `midi` / `tick`.

| Mode | Behaviour | Flag |
|---|---|---|
| `Instant` (default) | all bytes of a message queued at once, one receive interrupt (the path of `arm-lle-bench`); no wrapper is built | `--input-mode instant` |
| `Paced` | `UartPacer` queues the bytes; each tick adds 31,250 credit and a byte costs 240,000 (`TICK_HZ * 10 bits`), so one byte completes every 7.68 ticks (first byte of a burst after 8 ticks, an idle line keeps no credit); the byte goes to `ArmHost::midi` as a 1-byte call (one interrupt) before the tick runs | `--input-mode paced` (`lle_engine_run`) |

| Item | Tag | Evidence |
|---|---|---|
| Divisor 456, 8N1, FIFO trigger 1 byte (`DLL 0xC8`, `DLH 1`, `LCR 3`, `FCR 7`) | `VERIFIED` | `python -I tools/arm_keybed_link.py` (decode of `0xC0067820..0xC00678A8`) |
| UART clock 228 MHz (gives exactly 31250) | `ASSUMED` | OQ52 (3) |
| 31250 baud and 7.68 ticks per byte (follow from the divisor only with the 228 MHz clock) | `ASSUMED` | OQ52 (3) |
| `TICK_HZ = 24,000` | `ASSUMED` | audit row A05 |
| Parser forwards note-on velocity unchanged; note-on 0 becomes note-off with release velocity `0x40`; `0x80` forwards its velocity | `VERIFIED` | same tool, `note_on_zero_velocity` |
| MIDI CC 64 / 66 / 67 / 11 as the pedal inputs, half-pedal, aftertouch source, keybed velocity and release velocity | `ASSUMED` | OQ52 |

Tests: `keybed::tests::*` (instant forwards whole messages; paced delivers at ticks 7, 15, 23; 192 ticks carry exactly 25 bytes; idle line keeps no credit; everything else forwarded), `nord-tools keybed_link::tests::*` (script order, equal bytes in both modes, compare logic, an optional real-firmware run that returns early without `NS4_ARM_CODE`, `NS4_ARM_SRAM`, `NS4_ARM_EEPROM`), `lle_engine_run` argument test, `tools/tests/test_arm_keybed_link.py`. Counter result on the real image: [keybed-link](../research/keybed-link.md) s4.

## Not covered (blocked on `ns4-lle5`)

Applying events to the ARM0 input queues, the real `.ns4b` program store (`ns4-pyqg`), real OLED / LED data from the engine, and drawing OLED / LEDs and the bridge status line in the editor are not done. The plugin bridge needs an engine to attach (`LleBridge::attach_backend`) and `LleBackend::probe` to report it. Not run: Windows and macOS hosts (the bridge uses only atomics and `Vec` built at `initialize`, but nothing was run on those OSes; a real DAW was not run on Linux either).
