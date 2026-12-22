//! The block sync of the per-layer Synth oscillator modes makes no allocator call, held by a
//! program or armed. Own test binary because of the counting `#[global_allocator]`.

use nord_core::engine::Stage4Engine;
use nord_plugin::params::Stage4Params;
use nord_plugin::program_hold::Group;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

thread_local! {
    static CALLS: Cell<Option<usize>> = const { Cell::new(None) };
}

struct Counting;

fn count() {
    CALLS.with(|c| c.set(c.get().map(|n| n + 1)));
}

// SAFETY: forwards to `System`; the counter is a thread-local `Cell` that never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count();
        System.dealloc(p, l)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn syncing_with_a_held_program_and_an_armed_layer_mode_does_not_allocate() {
    let p = Arc::new(Stage4Params::default());
    p.program_hold.bind(&p);
    let mut engine = Stage4Engine::new(48_000.0);
    p.sync_to_engine(&mut engine);
    p.program_hold.hold(Group::PROGRAM);
    CALLS.with(|c| c.set(Some(0)));
    p.sync_to_engine(&mut engine);
    p.program_hold
        .arm(1 << Group::SynthModeB as u32 | 1 << Group::Synth as u32);
    p.sync_to_engine(&mut engine);
    let calls = CALLS.with(|c| c.replace(None)).unwrap_or(0);
    assert_eq!(calls, 0, "sync made {calls} allocator calls");
}
