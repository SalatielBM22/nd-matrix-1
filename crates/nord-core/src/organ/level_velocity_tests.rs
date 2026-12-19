//! The default organ level does not follow the key velocity, for every engine (D334).
//!
//! The firmware organ weights carry no velocity: the key handler `0xC00BF890` receives the curve
//! value (416 at velocity 100) but no sender uses it, and the ARM messages for velocity 1, 32, 64
//! and 127 equal those of velocity 100 for B3, Vox and Pipe1 (VERIFIED negative, run,
//! `docs/research/keydown-zones.md` section 4). Farfisa and Pipe2 were not part of that run; their
//! native default also ignores the velocity, checked here. The piano follows velocity (about
//! 10 dB between velocity 40 and 127), so an organ that followed it would change the organ minus
//! piano balance: `docs/research/organ-level-hardware-balance.md` section 5.

use super::OrganModel;
use crate::engine::Stage4Engine;
use crate::midi::MidiEvent;

const FS: f32 = 48_000.0;

/// Default flags render of one held note: the first 0.2 s of the organ layer only.
fn render(model: OrganModel, velocity: u8) -> Vec<[f32; 2]> {
    let mut e = Stage4Engine::new(FS);
    for l in e.layer_levels.iter_mut() {
        l.base = 0.0;
    }
    e.layer_levels[0].base = 0.5;
    e.organ_a.model = model;
    e.organ_a.rotary_enabled = false;
    e.handle_midi(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity,
    });
    (0..9_600).map(|_| e.render_frame()).collect()
}

fn rms(v: &[[f32; 2]]) -> f64 {
    let s: f64 = v.iter().map(|f| f64::from(f[0]).powi(2)).sum();
    (s / v.len() as f64).sqrt()
}

#[test]
fn default_organ_level_ignores_the_velocity_on_every_engine() {
    for model in [
        OrganModel::B3,
        OrganModel::Vox,
        OrganModel::Farfisa,
        OrganModel::Pipe1,
        OrganModel::Pipe2,
    ] {
        let soft = render(model, 40);
        let loud = render(model, 127);
        let (a, b) = (rms(&soft), rms(&loud));
        assert!(a > 1e-4, "{model:?} must sound at velocity 40 (rms {a})");
        let db = 20.0 * (b / a).log10();
        assert!(db.abs() < 0.1, "{model:?} follows the velocity: {db:.2} dB");
    }
}
