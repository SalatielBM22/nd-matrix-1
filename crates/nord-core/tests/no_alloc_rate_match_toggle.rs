//! Switching the FX rate match (a firmware preset button) on the audio thread makes no allocator
//! call (D481). Its own test binary with a counting `#[global_allocator]`, armed per thread.

use nord_core::engine::Stage4Engine;
use nord_core::render_opts::FirmwareOptions;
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

#[test]
fn switching_the_rate_match_off_and_on_is_allocation_free() {
    let on = FirmwareOptions::default();
    let off = FirmwareOptions {
        fx_rate_match: false,
        ..on
    };
    for sample_rate in [48_000.0f32, 96_000.0] {
        let mut e = Stage4Engine::new(sample_rate);
        on.apply_exact(&mut e);
        EVENTS.with(|n| n.set(0));
        ARMED.with(|a| a.set(true));
        for _ in 0..3 {
            off.apply_exact(&mut e);
            on.apply_exact(&mut e);
            on.apply_exact(&mut e);
        }
        ARMED.with(|a| a.set(false));
        assert_eq!(EVENTS.with(Cell::get), 0, "{sample_rate} Hz");
        assert!(e.fx_chains.iter().all(|c| c.fx_rate_match()));
    }
}
