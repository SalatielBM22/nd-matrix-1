//! `SAMPLES` unison (manual p.36, audit G04): detuned, panned copies of the recording.

use super::test_util::render_n;
use super::*;
use std::sync::Arc;

fn layer(unison: u8) -> SynthLayer {
    let pcm: Vec<f32> = (0..4096).map(|i| 0.4 * (i as f32 * 0.05).sin()).collect();
    let sound = SynthSampleSound::new_synthetic("U", 60, &pcm, 48_000.0, Some((0, 4096)), 0);
    let mut s = SynthLayer::new(48_000.0);
    s.osc_mode = SynthOscMode::Sample;
    s.unison = unison;
    s.load_sample(Some(Arc::new(sound)));
    s.note_on(60, 100);
    s
}

fn side_difference(frames: &[[f32; 2]]) -> f32 {
    frames.iter().map(|f| (f[0] - f[1]).abs()).sum()
}

#[test]
fn unison_spreads_a_mono_recording_across_the_stereo_field() {
    let dry = render_n(&mut layer(0), 4_800);
    let wide = render_n(&mut layer(3), 4_800);
    assert!(side_difference(&dry) < 1e-3, "no unison stays centred");
    assert!(
        side_difference(&wide) > 1.0,
        "unison pans the partner voices"
    );
}

#[test]
fn partner_voices_read_the_recording_at_detuned_speeds() {
    let mut s = layer(1);
    render_n(&mut s, 9_600);
    let v = &s.voices[0];
    // setting 1 is -2 / +2 cents: the two read heads drift apart by about 4 cents of 9 600 steps
    assert_ne!(v.uni_sample_pos[0], v.uni_sample_pos[1]);
    assert!(v.uni_sample_pos[0] > 0.0 && v.uni_sample_pos[1] > 0.0);
    assert_eq!(v.uni_sample_pos[2], 0.0, "setting 1 uses two voices");
    let mut off = layer(0);
    render_n(&mut off, 9_600);
    let dry_pos = off.voices[0].sample_pos;
    assert_eq!(
        off.voices[0].uni_sample_pos, [dry_pos; 4],
        "heads follow the dry one"
    );
}

#[test]
fn switching_unison_on_while_a_note_sounds_continues_the_recording() {
    let mut s = layer(0);
    render_n(&mut s, 9_600);
    let at = s.voices[0].sample_pos;
    s.unison = 3;
    render_n(&mut s, 64);
    for (k, p) in s.voices[0].uni_sample_pos.iter().enumerate() {
        assert!(
            *p > at && *p < at + 200.0,
            "head {k} restarted at {p}, dry was {at}"
        );
    }
    s.unison = 0;
    render_n(&mut s, 64);
    assert!(s.voices[0].sample_pos > at + 32.0, "the dry head moved on");
}

#[test]
fn unison_keeps_the_level_of_the_dry_sample() {
    let energy = |f: &[[f32; 2]]| f.iter().map(|x| x[0] * x[0] + x[1] * x[1]).sum::<f32>();
    let (dry, wide) = (
        energy(&render_n(&mut layer(0), 4_800)),
        energy(&render_n(&mut layer(3), 4_800)),
    );
    assert!(wide > 0.25 * dry && wide < 4.0 * dry, "{dry} vs {wide}");
}

/// `--synth-unison-weights` carries oscillator-stage words; a SAMPLES layer keeps the default sum.
#[test]
fn firmware_unison_weights_leave_samples_alone() {
    for unison in [1, 3] {
        let mut on = layer(unison);
        on.unison_fw_weights = true;
        assert_eq!(
            render_n(&mut on, 2_400),
            render_n(&mut layer(unison), 2_400),
            "unison {unison}"
        );
    }
}
