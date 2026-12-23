//! `PianoLayer::firmware_stream_edges` end to end (`stream_edge`): what a render hears at the
//! start and the loop seam of a stroke, and that nothing else moves.

use super::{NpnoSound, PianoLayer, SampleInterp};
use crate::piano::q31_kernel::Y_PER_UNIT;
use std::sync::Arc;

/// A stroke at the engine rate (step 1), integer PCM, with a record history and a loop whose
/// samples after the loop end differ from those after the loop start.
fn sound(history: Option<[i32; 4]>, loop_points: Option<(usize, usize)>) -> Arc<NpnoSound> {
    let fs = 48_000.0;
    let pcm: Vec<f32> = (0..400)
        .map(|i| ((i * 37) % 101 - 50) as f32 * 40.0 / Y_PER_UNIT)
        .collect();
    let mut snd = NpnoSound::new_synthetic("t", 69, &pcm, fs);
    let st = &mut snd.strokes[0];
    st.integer_pcm = true;
    st.hw_history = history.map(|h| [h.map(|y| y as f32 / Y_PER_UNIT); 2]);
    st.loop_start = loop_points.map(|l| l.0);
    st.loop_end = loop_points.map(|l| l.1);
    Arc::new(snd)
}

fn render(edges: bool, interp: SampleInterp, snd: Arc<NpnoSound>, note: u8) -> Vec<f32> {
    let mut p = PianoLayer::new(48_000.0);
    p.string_resonance_enabled = false;
    p.pedal_noise_enabled = false;
    p.sample_interp = interp;
    p.firmware_stream_edges = edges;
    p.set_sound(Some(snd));
    p.note_on(note, 100);
    (0..600).map(|_| p.render_frame()[0]).collect()
}

fn differing(a: &[f32], b: &[f32]) -> Vec<usize> {
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// Read position of each output frame for note 70 (one semitone up, so the kernel runs at
/// fractional phases; at phase 0 it passes one sample through and no other tap matters).
fn positions(loop_points: Option<(usize, usize)>, frames: usize) -> Vec<f64> {
    let step = f64::from(2.0f32.powf(1.0 / 12.0));
    std::iter::successors(Some(0.0f64), |p| {
        let next = p + step;
        Some(match loop_points {
            Some((ls, le)) => super::sample_loop::wrap(next, ls, le),
            None => next,
        })
    })
    .take(frames)
    .collect()
}

#[test]
fn only_the_first_two_positions_of_a_stroke_change_at_the_start() {
    let snd = sound(Some([3000, -3000, 3000, -3000]), None);
    let off = render(false, SampleInterp::SmpQ31Hw, snd.clone(), 70);
    let on = render(true, SampleInterp::SmpQ31Hw, snd, 70);
    let d = differing(&off, &on);
    let pos = positions(None, off.len());
    assert!(!d.is_empty() && d.iter().all(|&i| pos[i] < 2.0), "{d:?}");
}

#[test]
fn a_looped_note_reads_the_loop_start_after_the_loop_end() {
    let lp = Some((100, 200));
    let snd = sound(Some([0; 4]), lp);
    let off = render(false, SampleInterp::SmpQ31Hw, snd.clone(), 70);
    let on = render(true, SampleInterp::SmpQ31Hw, snd, 70);
    let pos = positions(lp, off.len());
    let d: Vec<usize> = differing(&off, &on)
        .into_iter()
        .filter(|&i| pos[i] >= 2.0)
        .collect();
    assert!(
        d.iter().any(|&i| i > 200),
        "the seam differs on later passes: {d:?}"
    );
    assert!(d.iter().all(|&i| pos[i] >= 197.0), "{d:?}");
}

#[test]
fn a_fractional_step_changes_the_seam_on_both_interpolators() {
    for interp in [SampleInterp::SmpQ31, SampleInterp::SmpQ31Hw] {
        let snd = sound(Some([0; 4]), Some((100, 200)));
        let off = render(false, interp, snd.clone(), 70);
        let on = render(true, interp, snd, 70);
        assert!(differing(&off, &on).iter().any(|&i| i > 2), "{interp:?}");
    }
}

#[test]
fn cubic_and_strokes_without_a_record_are_untouched() {
    for (history, interp) in [
        (None, SampleInterp::SmpQ31Hw),
        (Some([3000; 4]), SampleInterp::Cubic),
    ] {
        let snd = sound(history, Some((100, 200)));
        assert_eq!(
            render(false, interp, snd.clone(), 70),
            render(true, interp, snd, 70),
            "{interp:?}"
        );
    }
}

#[test]
fn the_switch_is_off_by_default() {
    assert!(!PianoLayer::new(48_000.0).firmware_stream_edges);
}
