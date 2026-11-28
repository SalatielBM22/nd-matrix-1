//! Offline versus live (bean `ns4-lle9`): the host MIDI that travels through the plugin's LLE
//! bridge (host event, sample offset, wait-free ring, drain) leaves the engine in exactly the
//! state the same events give when applied to the offline engine directly, so the host buffer
//! and the engine digest are bit-identical. The engine is the synthetic world of
//! `nord_lle::golden::synth` (no firmware); the real firmware is covered by `lle_golden`.
//!
//! The engine is not `Send` (its chips are `Box<dyn BusNode>`), so it runs on the test thread as
//! the engine side of the bridge (`take_engine_ends` + `drain_stamped`), the way an engine thread
//! would, not as an attached backend.
//!
//! Real-time scope, stated exactly: the counting allocator is armed around the HOST side only
//! (`forward_host_event`, `scan_params`, `end_block`) and around `drain_stamped` into a
//! preallocated sink. The engine itself allocates while it runs (`Vec`s in the bus, documented
//! in `docs/specs/lle-engine.md`): it is an offline oracle, no `process_block` exists yet, so no
//! claim is made about it. Own test binary: it installs a counting `#[global_allocator]`.

use nih_plug::prelude::NoteEvent;
use nord_core::lle_io::{LleEvent, LleInput};
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::scenario::find;
use nord_lle::golden::synth::SynthWorld;
use nord_lle::golden::world::World;
use nord_lle::tiers::EngineTiers;
use nord_plugin::lle_bridge::fake::FakeBackend;
use nord_plugin::lle_bridge::{drain_stamped, LleBridge};
use nord_plugin::midi::to_core_midi_event;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn note_event() {
    let _ = ARMED.try_with(|armed| {
        if armed.get() {
            let _ = EVENTS.try_with(|n| n.set(n.get() + 1));
        }
    });
}

// SAFETY: forwards unchanged arguments to `System`; counting touches only const thread-locals.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_event();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_event();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note_event();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note_event();
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn count_allocator_calls(f: impl FnOnce()) -> usize {
    EVENTS.with(|n| n.set(0));
    ARMED.with(|a| a.set(true));
    f();
    ARMED.with(|a| a.set(false));
    EVENTS.with(Cell::get)
}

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

fn engine() -> LleEngine<Box<dyn nord_lle::arm::ArmHost>> {
    let sc = find("fx-chain").unwrap();
    let b = SynthWorld.build(sc).unwrap();
    LleEngine::new_tiered(
        b.arm,
        b.chips,
        b.routes,
        Precision::Exact,
        EngineTiers::BASELINE,
    )
    .unwrap()
}

/// Engine fed by the bridge: host events forwarded into the ring, drained by the engine side.
fn live(forward: bool) -> LleEngine<Box<dyn nord_lle::arm::ArmHost>> {
    let mut e = engine();
    let mut bridge = LleBridge::active(256);
    let mut ends = bridge.take_engine_ends().unwrap();
    for block in 0..BLOCKS {
        let events = script(block);
        if forward {
            let allocs = count_allocator_calls(|| {
                for ev in &events {
                    bridge.forward_host_event(ev);
                }
                bridge.scan_params();
                bridge.end_block();
            });
            assert_eq!(
                allocs, 0,
                "block {block}: the host side of the bridge must not allocate"
            );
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
    e
}

/// The offline reference: the same events, converted the same way, applied at the same tick.
fn offline() -> LleEngine<Box<dyn nord_lle::arm::ArmHost>> {
    let mut e = engine();
    for block in 0..BLOCKS {
        for ev in script(block) {
            let core = to_core_midi_event(&ev).expect("the script holds forwardable events");
            e.handle_event(LleEvent::from(core));
        }
        e.run_ticks(TICKS_PER_BLOCK).unwrap();
    }
    e
}

#[test]
fn the_live_bridge_and_the_offline_engine_produce_identical_samples() {
    let (mut a, mut b) = (live(true), offline());
    let bits = |e: &LleEngine<_>| -> Vec<u32> {
        let h = e.host();
        h.left.iter().chain(&h.right).map(|x| x.to_bits()).collect()
    };
    let (want, got) = (bits(&b), bits(&a));
    assert!(want.len() > 100, "frames: {}", want.len());
    assert_eq!(got, want, "host buffer, bit for bit");
    assert_eq!(a.digest(), b.digest(), "engine state digest");
    assert_eq!(a.stats.events_midi, b.stats.events_midi);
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
    // the negative control: the comparison above is sensitive to the events
    let (silent, mut played) = (live(false), live(true));
    assert_ne!(silent.host(), played.host());
    assert_ne!(
        {
            let mut s = silent;
            s.digest()
        },
        played.digest()
    );
}

#[test]
fn the_ring_and_drain_path_allocates_nothing_into_a_preallocated_sink() {
    let mut bridge = LleBridge::active(64);
    let mut ends = bridge.take_engine_ends().unwrap();
    let mut sink = FakeBackend::new();
    let events: Vec<NoteEvent<()>> = (0..BLOCKS).flat_map(script).collect();
    let allocs = count_allocator_calls(|| {
        for ev in &events {
            bridge.forward_host_event(ev);
        }
        let n = drain_stamped(&mut sink, &mut ends.events);
        assert_eq!(n, events.len());
    });
    assert_eq!(allocs, 0, "forward and drain");
    assert_eq!(sink.log().len(), events.len());
    // offsets survive the ring: the first block-3 event is at offset 0, the second at 37
    assert_eq!([sink.log()[0].0, sink.log()[1].0], [0, 37]);
}
