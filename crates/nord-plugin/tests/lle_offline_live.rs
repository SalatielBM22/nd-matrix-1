//! Offline versus live (bean `ns4-lle10`): the host MIDI that travels through the plugin's LLE
//! bridge (host event, sample offset, wait-free ring, drain) leaves the engine in exactly the
//! state the same events give when applied to the offline engine directly, so the host buffer,
//! the engine digest and, per chip, the ARM message stream each DSP chip accepted and the
//! digest of what it produced (a `Tap` on every chip) are bit-identical. The engine is the
//! synthetic world of `nord_lle::golden::synth` (no firmware); the real firmware is covered by
//! `lle_golden`.
//!
//! The engine is not `Send` (its chips are `Box<dyn BusNode>`), so it runs on the test thread as
//! the engine side of the bridge (`take_engine_ends` + `drain_stamped`), the way an engine thread
//! would, not as an attached backend. The ARM here is the scripted `EchoArm`: the messages the
//! chips accept are what that ARM made of the events, so equal streams show the bridge delivered
//! the same events at the same ticks; they say nothing about the firmware ARM.
//!
//! No allocation claim is made here: the real-time allocation check of the host side of the
//! bridge is `lle_bridge.rs::process_with_an_active_bridge_and_backend_allocates_nothing`, which
//! runs `process()` with bound parameters and an attached backend. The engine itself allocates
//! while it runs (`Vec`s in the bus, `docs/specs/lle-engine.md`): it is an offline oracle.

use nih_plug::prelude::NoteEvent;
use nord_core::lle_io::{LleEvent, LleInput};
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::run::tap_chips;
use nord_lle::golden::scenario::find;
use nord_lle::golden::synth::SynthWorld;
use nord_lle::golden::tap::{Capture, Shared};
use nord_lle::golden::world::World;
use nord_lle::tiers::EngineTiers;
use nord_plugin::lle_bridge::fake::FakeBackend;
use nord_plugin::lle_bridge::{drain_stamped, LleBridge};
use nord_plugin::midi::to_core_midi_event;

/// ARM ticks the engine runs per audio block (ASSUMED: any fixed number; the equality does not
/// depend on it).
const TICKS_PER_BLOCK: u64 = 6;
const BLOCKS: usize = 40;

fn note(timing: u32, on: bool, note: u8) -> NoteEvent<()> {
    if on {
        NoteEvent::NoteOn {
            timing,
            voice_id: None,
            channel: 0,
            note,
            velocity: 0.8,
        }
    } else {
        NoteEvent::NoteOff {
            timing,
            voice_id: None,
            channel: 0,
            note,
            velocity: 0.0,
        }
    }
}

/// The host script: events per block with their sample offsets.
fn script(block: usize) -> Vec<NoteEvent<()>> {
    match block {
        3 => vec![note(0, true, 60), note(37, true, 64)],
        12 => vec![
            NoteEvent::MidiCC {
                timing: 5,
                channel: 0,
                cc: 64,
                value: 1.0,
            },
            note(90, true, 67),
        ],
        24 => vec![note(1, false, 60), note(2, false, 64)],
        _ => vec![],
    }
}

type Engine = LleEngine<Box<dyn nord_lle::arm::ArmHost>>;

/// The engine of the `fx-chain` scenario with a tap on every chip.
fn engine() -> (Engine, Vec<Shared>) {
    let sc = find("fx-chain").unwrap();
    let b = SynthWorld.build(sc).unwrap();
    let (chips, taps) = tap_chips(b.chips);
    let e = LleEngine::new_tiered(
        b.arm,
        chips,
        b.routes,
        Precision::Exact,
        EngineTiers::BASELINE,
    )
    .unwrap();
    (e, taps)
}

/// Engine fed by the bridge: host events forwarded into the ring, drained by the engine side.
/// With `forward` off the ring stays empty (the negative control).
fn live(forward: bool) -> (Engine, Vec<Shared>) {
    let (mut e, taps) = engine();
    let mut bridge = LleBridge::active(256);
    let mut ends = bridge.take_engine_ends().unwrap();
    for block in 0..BLOCKS {
        let events = script(block);
        if forward {
            for ev in &events {
                bridge.forward_host_event(ev);
            }
        }
        let drained = drain_stamped(&mut e, &mut ends.events);
        assert_eq!(
            drained,
            if forward { events.len() } else { 0 },
            "block {block}"
        );
        e.run_ticks(TICKS_PER_BLOCK).unwrap();
    }
    assert_eq!(bridge.overflow_count(), 0);
    (e, taps)
}

/// The offline reference: the same events, converted the same way, applied at the same tick.
fn offline() -> (Engine, Vec<Shared>) {
    let (mut e, taps) = engine();
    for block in 0..BLOCKS {
        for ev in script(block) {
            let core = to_core_midi_event(&ev).expect("the script holds forwardable events");
            e.handle_event(LleEvent::from(core));
        }
        e.run_ticks(TICKS_PER_BLOCK).unwrap();
    }
    (e, taps)
}

fn captures(taps: &[Shared]) -> Vec<Capture> {
    taps.iter().map(Shared::snapshot).collect()
}

#[test]
fn the_live_bridge_and_the_offline_engine_produce_identical_samples() {
    let ((mut a, live_taps), (mut b, offline_taps)) = (live(true), offline());
    let bits = |e: &Engine| -> Vec<u32> {
        let h = e.host();
        h.left.iter().chain(&h.right).map(|x| x.to_bits()).collect()
    };
    let (want, got) = (bits(&b), bits(&a));
    assert!(want.len() > 100, "frames: {}", want.len());
    assert_eq!(got, want, "host buffer, bit for bit");
    assert_eq!(a.digest(), b.digest(), "engine state digest");
    // the streams the chips saw: what each accepted from the ARM (with the pass it arrived
    // before) and what it produced
    let (live_caps, offline_caps) = (captures(&live_taps), captures(&offline_taps));
    assert_eq!(
        live_caps, offline_caps,
        "per-chip ARM posts and output digests"
    );
    assert!(
        live_caps.iter().any(|c| c.posts.len() >= 6),
        "the keys reached the chips as ARM messages: {:?}",
        live_caps.iter().map(|c| c.posts.len()).collect::<Vec<_>>()
    );
    assert!(live_caps.iter().all(|c| c.passes > 0 && c.out.finite()));
    assert!(
        a.stats.events_midi >= 6,
        "events reached ARM0: {}",
        a.stats.events_midi
    );
    // finite, and not silence: equality of two silent runs would prove nothing
    let h = a.host();
    assert!(h.left.iter().chain(&h.right).all(|x| x.is_finite()));
    assert!(
        h.left.iter().chain(&h.right).any(|x| *x != 0.0),
        "the keys sounded"
    );
}

#[test]
fn without_the_forwarded_events_the_live_run_differs() {
    // the negative control: the comparison above is sensitive to the events, host buffer, state
    // digest and the per-chip streams alike
    let ((mut silent, silent_taps), (mut played, played_taps)) = (live(false), live(true));
    assert_ne!(silent.host(), played.host());
    assert_ne!(silent.digest(), played.digest());
    assert_ne!(captures(&silent_taps), captures(&played_taps));
    assert!(captures(&silent_taps).iter().all(|c| c.posts.is_empty()));
}

#[test]
fn host_events_keep_their_sample_offsets_and_order_through_the_ring() {
    let mut bridge = LleBridge::active(64);
    let mut ends = bridge.take_engine_ends().unwrap();
    let mut sink = FakeBackend::new();
    let events: Vec<NoteEvent<()>> = (0..BLOCKS).flat_map(script).collect();
    for ev in &events {
        bridge.forward_host_event(ev);
    }
    assert_eq!(drain_stamped(&mut sink, &mut ends.events), events.len());
    assert_eq!(sink.log().len(), events.len());
    // offsets survive the ring: the first block-3 event is at offset 0, the second at 37
    assert_eq!([sink.log()[0].0, sink.log()[1].0], [0, 37]);
    let offsets: Vec<u32> = sink.log().iter().map(|e| e.0).collect();
    assert_eq!(offsets, [0, 37, 5, 90, 1, 2]);
}
