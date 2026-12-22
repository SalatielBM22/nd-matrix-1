//! D-PRNUM: switching the OS-update-file organ options on a reserved engine (the audio thread)
//! makes no allocator call. With `NS4_WAVE_TABLES` unset there is nothing to build and the switch
//! must still be free; set it to an update file to check the stages themselves. Its own test binary
//! with a counting `#[global_allocator]`, armed per thread.

use nord_core::engine::{LayerInitTarget, Stage4Engine};
use nord_core::organ::{OrganModel, ToneWheelSource};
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

fn counted(f: impl FnOnce()) -> usize {
    EVENTS.with(|n| n.set(0));
    ARMED.with(|a| a.set(true));
    f();
    ARMED.with(|a| a.set(false));
    EVENTS.with(Cell::get)
}

fn every_organ_option() -> FirmwareOptions {
    FirmwareOptions {
        b3_wheel_law: Some(true),
        b3_key_weights: Some(true),
        b3_percussion_weights: Some(true),
        farfisa_processor: Some(true),
        b3_bass_processor: Some(true),
        b3_processor: Some(true),
        synth_wave_bank: true,
        ..FirmwareOptions::default()
    }
}

/// Holds a chord on organ A in each model with a stage and renders a few blocks.
fn play(e: &mut Stage4Engine) {
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    for (model, bass) in [
        (OrganModel::B3, false),
        (OrganModel::B3, true),
        (OrganModel::Farfisa, false),
    ] {
        e.organ_a.model = model;
        e.organ_a.b3_bass_mode = bass;
        for note in [36, 60, 64] {
            e.organ_a.note_on(note);
        }
        for _ in 0..4 {
            e.process_block(&mut l, &mut r);
        }
        for note in [36, 60, 64] {
            e.organ_a.note_off(note);
        }
        e.process_block(&mut l, &mut r);
    }
}

#[test]
fn switching_the_organ_options_on_and_off_is_allocation_free() {
    let off = FirmwareOptions::default();
    let on = every_organ_option();
    let mut e = Stage4Engine::new(48_000.0);
    e.reserve_audio_stages();
    e.organ_a.tonewheel_source = ToneWheelSource::B3Wheels;
    off.apply_exact(&mut e);
    play(&mut e); // warm up what rendering builds with every option off
    for round in 0..3 {
        let switch = counted(|| {
            on.apply_exact(&mut e);
            on.apply_exact(&mut e); // the panel re-sends the options often
        });
        assert_eq!(switch, 0, "round {round}: switching on");
        assert_eq!(counted(|| off.apply_exact(&mut e)), 0, "round {round}: off");
    }
}

#[test]
fn a_replaced_layer_takes_the_options_again_without_allocating() {
    let on = every_organ_option();
    let mut e = Stage4Engine::new(48_000.0);
    e.reserve_audio_stages();
    on.apply_exact(&mut e);
    let had_stage = e.organ_a.b3_firmware_loaded();
    assert_eq!(had_stage, std::env::var_os("NS4_WAVE_TABLES").is_some());
    play(&mut e);
    for round in 0..2 {
        e.layer_init(LayerInitTarget::OrganAb);
        e.organ_a.tonewheel_source = ToneWheelSource::B3Wheels;
        assert_eq!(counted(|| on.apply_exact(&mut e)), 0, "round {round}");
        assert_eq!(e.organ_a.b3_firmware_loaded(), had_stage, "round {round}");
        assert_eq!(
            e.organ_a.b3_bass_firmware_loaded(),
            had_stage,
            "round {round}"
        );
        assert_eq!(
            e.organ_a.farfisa_firmware_loaded(),
            had_stage,
            "round {round}"
        );
    }
}
