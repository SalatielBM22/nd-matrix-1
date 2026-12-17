//! Proves `Stage4Engine::new` warms the FM / P-word CSV caches `FmProgram::select` reads, so the
//! very first `Fm`-mode program a host loads does not pay for the parse on the audio thread.
//!
//! Own test binary (same scheme as `no_alloc_audio_path.rs`; docs/specs/telemetry.md, "Allocation
//! proof"): a fresh process guarantees the caches (`fw_fm::table::fm_table`, `p_words::tables`,
//! both process-wide `OnceLock`s) are genuinely cold here, unlike a test sharing a binary with one
//! that already warmed them (e.g. `no_alloc_audio_path.rs`'s own FM test), which would pass
//! regardless of whether `Stage4Engine::new` does its job.
//!
//! `synth_params::apply_decoded_layer` builds a layer-constant `FmProgram` for every `Fm`-mode
//! synth layer regardless of the opt-in `fw_fm_voice` flag (D305: the program is kept ready for a
//! flag flip mid-note), so the first `Fm` program a host ever loads reaches `FmProgram::select`
//! through `process()`'s `drain_loads` -> `Loaded::apply` -> `apply_program`, whether or not the
//! firmware option is enabled (CodeRabbit, PR #866).

use nord_core::engine::Stage4Engine;
use nord_core::synth::FmProgram;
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

// SAFETY: forwards unchanged arguments to `System`; counting only touches const thread-locals.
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

#[test]
fn the_counter_sees_allocations_and_frees() {
    let n = count_allocator_calls(|| {
        let v: Vec<u8> = Vec::with_capacity(64);
        std::hint::black_box(&v);
        drop(v);
    });
    assert_eq!(n, 2);
    assert_eq!(count_allocator_calls(|| {}), 0);
}

#[test]
fn the_first_ever_fm_select_after_engine_creation_does_not_allocate() {
    // Not real-time safe (boxes the layers, D305 warms the FM / P-word caches here too): run
    // outside the counted region, same as every other engine construction in this suite.
    let _e = Stage4Engine::new(48_000.0);
    let calls = count_allocator_calls(|| {
        let program = FmProgram::select(1, 0, 8);
        std::hint::black_box(&program);
    });
    assert_eq!(
        calls, 0,
        "the first FmProgram::select after engine creation made {calls} allocator calls"
    );
}
