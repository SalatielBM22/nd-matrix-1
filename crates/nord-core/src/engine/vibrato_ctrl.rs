//! Mod wheel and aftertouch as the Synth vibrato depth controller (`VibMode` WHL and A.T.).

use super::*;
use crate::synth_types::VibratoMode;

impl Stage4Engine {
    /// Copies the wheel or aftertouch position to the `vibrato_ctrl` of every Synth layer whose
    /// vibrato mode listens to it. Pedal mode keeps its own writer (`pedal_assign.rs`). Allocation
    /// free.
    ///
    /// ASSUMED: depth is linear in the controller position `v / 127` (full depth at the top, the
    /// same depth `VibMode ON` plays); no hardware capture of the wheel to depth map exists. A
    /// recording of the wheel at 0, 64 and 127 with `VibMode WHL` would confirm it.
    pub(super) fn sync_vibrato_controllers(&mut self) {
        let wheel = self.morph_controllers.mod_wheel;
        let pressure = self.morph_controllers.aftertouch;
        for synth in [&mut self.synth_a, &mut self.synth_b, &mut self.synth_c] {
            match synth.vibrato_mode {
                VibratoMode::Wheel => synth.vibrato_ctrl = wheel,
                VibratoMode::Aftertouch => synth.vibrato_ctrl = pressure,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(mode: VibratoMode, wheel: Option<u8>, pressure: Option<u8>) -> Vec<[f32; 2]> {
        let mut e = Stage4Engine::new(48_000.0);
        e.scene.scene_1_mask = 1 << LayerId::SynthA as u8;
        e.synth_a.vibrato_mode = mode;
        e.synth_a.vibrato_depth_cents = 100.0;
        e.synth_a.vibrato_rate_hz = 6.0;
        if let Some(v) = wheel {
            e.handle_midi(MidiEvent::ControlChange {
                channel: 0,
                controller: cc::MOD_WHEEL,
                value: v,
            });
        }
        if let Some(p) = pressure {
            e.handle_midi(MidiEvent::ChannelAftertouch {
                channel: 0,
                pressure: p,
            });
        }
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        (0..12_000).map(|_| e.render_frame()).collect()
    }

    #[test]
    fn wheel_mode_is_silent_at_rest_and_modulates_with_the_wheel() {
        let off = render(VibratoMode::Off, None, None);
        let rest = render(VibratoMode::Wheel, None, None);
        let full = render(VibratoMode::Wheel, Some(127), None);
        assert_eq!(off, rest, "wheel at 0 must equal vibrato off");
        assert_ne!(
            off[6000..],
            full[6000..],
            "wheel at 127 must bend the pitch"
        );
        let half = render(VibratoMode::Wheel, Some(64), None);
        assert_ne!(half[6000..], full[6000..], "depth follows the wheel");
    }

    #[test]
    fn aftertouch_mode_follows_pressure_and_ignores_the_wheel() {
        let off = render(VibratoMode::Off, None, None);
        let pressed = render(VibratoMode::Aftertouch, None, Some(127));
        let wheel_only = render(VibratoMode::Aftertouch, Some(127), None);
        assert_ne!(off[6000..], pressed[6000..]);
        assert_eq!(off, wheel_only, "wheel must not drive A.T. vibrato");
    }

    #[test]
    fn wheel_does_not_drive_the_other_modes() {
        let on = render(VibratoMode::On, Some(127), None);
        let on_rest = render(VibratoMode::On, None, None);
        assert_eq!(on, on_rest);
    }
}
