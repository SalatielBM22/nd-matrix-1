//! No allocator call in the standalone callback from the very first block (D480): the firmware
//! reverbs and FX stages exist when `standalone_engine` returns.

mod support;

use nord_core::midi::MidiEvent;
use nord_gui::audio::{
    render_frame_to_f32, standalone_engine, AudioCallback, AudioCommand, AudioMeter,
};
use std::sync::Arc;
use support::{count_allocator_calls, Counting};

#[global_allocator]
static ALLOC: Counting = Counting;

#[test]
fn the_first_callbacks_are_allocation_free() {
    let (tx, rx) = crossbeam_channel::bounded(16);
    let meter = Arc::new(AudioMeter::default());
    meter.set_sample_rate(48_000);
    let mut cb =
        AudioCallback::new(standalone_engine(48_000.0), rx, 2, meter).with_thread_boost(false);
    for note in [48u8, 60, 64, 67] {
        tx.send(AudioCommand::Midi(MidiEvent::NoteOn {
            channel: 0,
            note,
            velocity: 100,
        }))
        .unwrap();
    }
    let mut data = [0.0f32; 2 * 128];
    let calls = count_allocator_calls(|| {
        for _ in 0..64 {
            cb.run(&mut data, render_frame_to_f32);
        }
    });
    assert_eq!(calls, 0, "the callback made {calls} allocator calls");
}
