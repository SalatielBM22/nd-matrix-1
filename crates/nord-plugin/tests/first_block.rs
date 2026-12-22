//! No allocator call in `process()` from the very first block (D480): the firmware FX stages and
//! reverbs are reserved when the engine is built, so no warm-up hides a lazy build. Its own test
//! binary with a counting `#[global_allocator]`, armed per thread and only around `process()`.

use nih_plug::prelude::*;
use nord_core::cbin::{FxDecoded, ProgramDecoded};
use nord_core::midi::MidiEvent;
use nord_core::render_opts::FirmwareOptions;
use nord_plugin::loader::LoadJob;
use nord_plugin::NdMatrix1Plugin;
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

struct Init;
impl InitContext<NdMatrix1Plugin> for Init {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct Ctx(Transport);
impl ProcessContext<NdMatrix1Plugin> for Ctx {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        None
    }
    fn send_event(&mut self, _event: NoteEvent<()>) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

const FRAMES: usize = 128;

/// One block; returns (peak, allocator calls during `process()`).
fn process(plugin: &mut NdMatrix1Plugin, ctx: &mut Ctx) -> (f32, usize) {
    let (mut l, mut r) = (vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
    let mut buffer = Buffer::default();
    // SAFETY: the slices outlive `buffer` and are exactly `FRAMES` long.
    unsafe {
        buffer.set_slices(FRAMES, |o| *o = vec![&mut l[..], &mut r[..]]);
    }
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    EVENTS.with(|n| n.set(0));
    ARMED.with(|a| a.set(true));
    plugin.process(&mut buffer, &mut aux, ctx);
    ARMED.with(|a| a.set(false));
    let calls = EVENTS.with(Cell::get);
    drop(buffer);
    (l.iter().chain(&r).fold(0.0, |m, s| m.max(s.abs())), calls)
}

/// Every chain runs Mod 1, Mod 2 and reverb of the given raw types.
fn program(k: u8) -> ProgramDecoded {
    let mut p = ProgramDecoded::default();
    let set = |fx: &mut FxDecoded| {
        fx.mod1_enabled = true;
        fx.mod1_type_raw = k;
        fx.mod1_amount = 0.6;
        fx.mod2_enabled = true;
        fx.mod2_type_raw = k;
        fx.mod2_amount = 0.6;
        fx.reverb_enabled = true;
        fx.reverb_type_raw = k;
        fx.reverb_color = k % 3;
        fx.reverb_amount = 0.5;
    };
    set(&mut p.organ.fx);
    for fx in [&mut p.piano.fx_a, &mut p.piano.fx_b] {
        set(fx);
    }
    for fx in [&mut p.synth.fx_a, &mut p.synth.fx_b, &mut p.synth.fx_c] {
        set(fx);
    }
    p
}

#[test]
fn process_is_allocation_free_from_the_first_block_through_program_and_reverb_changes() {
    for sample_rate in [44_100.0f32, 48_000.0, 96_000.0] {
        let mut plugin = NdMatrix1Plugin::default();
        plugin.library_source = nord_plugin::auto_library::LibrarySource::None;
        assert!(plugin.initialize(
            &NdMatrix1Plugin::AUDIO_IO_LAYOUTS[0],
            &BufferConfig {
                sample_rate,
                min_buffer_size: None,
                max_buffer_size: FRAMES as u32,
                process_mode: ProcessMode::Realtime,
            },
            &mut Init,
        ));
        // SAFETY: `Transport` is plain data (numbers and options); all-zero is a valid value.
        let mut t: Transport = unsafe { std::mem::MaybeUninit::zeroed().assume_init() };
        t.sample_rate = sample_rate;
        let mut ctx = Ctx(t);
        for note in [48u8, 60, 64, 67] {
            assert!(plugin.note_tx.push(MidiEvent::NoteOn {
                channel: 0,
                note,
                velocity: 100,
            }));
        }
        let (_, first) = process(&mut plugin, &mut ctx);
        assert_eq!(first, 0, "{sample_rate} Hz: first block");
        let mut peak = 0.0f32;
        for k in 0..12u8 {
            assert!(plugin
                .load_tx
                .push(LoadJob::Program(Box::new(program(k))))
                .is_ok());
            for block in 0..8 {
                let (p, calls) = process(&mut plugin, &mut ctx);
                assert_eq!(calls, 0, "{sample_rate} Hz: program {k}, block {block}");
                peak = peak.max(p);
            }
        }
        assert!(peak > 0.0, "silent");
    }
}

/// D483: the opt-in firmware Leslie is reserved too, so switching it on and a host reset that
/// restores it into the spare engine (D442) make no allocator call.
#[test]
fn the_firmware_leslie_loads_and_resets_without_allocating() {
    let mut plugin = NdMatrix1Plugin::default();
    plugin.library_source = nord_plugin::auto_library::LibrarySource::None;
    assert!(plugin.initialize(
        &NdMatrix1Plugin::AUDIO_IO_LAYOUTS[0],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: FRAMES as u32,
            process_mode: ProcessMode::Realtime,
        },
        &mut Init,
    ));
    // SAFETY: `Transport` is plain data (numbers and options); all-zero is a valid value.
    let t: Transport = unsafe { std::mem::MaybeUninit::zeroed().assume_init() };
    let mut ctx = Ctx(t);
    let options = FirmwareOptions {
        leslie_firmware: true,
        ..FirmwareOptions::default()
    };
    assert!(plugin.load_tx.push(LoadJob::Firmware(options)).is_ok());
    assert_eq!(process(&mut plugin, &mut ctx).1, 0, "switching it on");
    assert!(plugin.engine.organ_a.leslie_fw.is_some());
    EVENTS.with(|n| n.set(0));
    ARMED.with(|a| a.set(true));
    plugin.reset();
    ARMED.with(|a| a.set(false));
    assert_eq!(EVENTS.with(Cell::get), 0, "reset");
    assert!(plugin.engine.organ_a.leslie_fw.is_some());
    assert_eq!(process(&mut plugin, &mut ctx).1, 0, "after the reset");
}
