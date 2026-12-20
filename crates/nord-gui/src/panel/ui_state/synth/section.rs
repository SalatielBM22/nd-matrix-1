//! SECTION EDIT (manual p.43) for the controls that do not go through [`SynthUi::edit`]: the
//! oscillator selection (WAVEFORM dials) and the KB ZONE buttons. Every other control reaches all
//! three layers through `edit` itself (see `SynthUi::grouped`).

use super::{Scope, SynthUi};
use crate::audio::{SynthEdit, SynthParam, SynthTarget};
use crate::panel::kb_zone;
use crate::panel::section_edit::layers_for;
use std::ops::Range;

impl SynthUi {
    /// Layers an edit of the focused layer writes (all three while SECTION EDIT is active).
    pub(crate) fn edit_layers(&self) -> Range<usize> {
        layers_for(self.focus, 3, self.section_edit)
    }

    /// Queue the oscillator writes of the focused layer's selection (mode, waveform, OSC CTRL ...).
    /// With SECTION EDIT the other layers take the same waveform selection first and get the same
    /// writes; each layer keeps its own Sample / Synth mode.
    pub(crate) fn resend_osc(&mut self) {
        let src = self.layer().clone();
        for i in self.edit_layers() {
            if i != self.focus {
                let l = &mut self.layers[i];
                (l.wave_type, l.wave_cat, l.wave_idx) = (src.wave_type, src.wave_cat, src.wave_idx);
                (l.fm_algo, l.osc_ctrl) = (src.fm_algo, src.osc_ctrl);
            }
            let mut v = Vec::new();
            self.layers[i].emit_osc(&mut |p| v.push(p));
            let target = SynthTarget::Layer(i as u8);
            self.out
                .extend(v.into_iter().map(|p| SynthEdit::Param(target, p)));
        }
    }

    /// KB ZONE step of the focused layer; with SECTION EDIT all Synth layers move to the same zone
    /// (the manual's "set the KB Zone for all Synth Layers at once", p.37).
    /// Octave shift limit of a layer in octaves (manual p.28: the OCTAVE SHIFT buttons move in
    /// 12-semitone steps, one octave up or down when the layer spans the whole keyboard, other
    /// limits for smaller zones).
    ///
    /// ASSUMED: the "other limits" of a zone are the engine's `-3..+3` (the range program files
    /// store, `synth_params.rs`); the manual does not give the zone table and the limit 3 has no
    /// source (the firmware `kOctaveShift` range is `-6..6`). Confirm on hardware.
    pub fn octave_limit(kb_zone: u8) -> i8 {
        if kb_zone == 0 {
            1
        } else {
            3
        }
    }

    /// OCTAVE SHIFT button: steps the focused layer's octave by `dir`, within its limit.
    pub(crate) fn step_octave(&mut self, dir: i32) {
        let lim = i32::from(Self::octave_limit(self.layer().kb_zone));
        let cur = i32::from(self.layer().octave);
        // A layer loaded beyond the limit (a program stores up to +-3) never jumps back across
        // it: stepping further out does nothing, stepping in moves one octave towards the range.
        if (dir > 0 && cur >= lim) || (dir < 0 && cur <= -lim) {
            return;
        }
        // Inward from beyond the limit is one octave (+3 -> +2 stays out of range, no jump).
        let o = if cur.abs() > lim {
            cur + dir
        } else {
            (cur + dir).clamp(-lim, lim)
        } as i8;
        if o != self.layer().octave {
            self.edit(Scope::Layer, SynthParam::Octave(o), |l| l.octave = o);
        }
    }

    pub(crate) fn step_zone(&mut self, forward: bool) {
        let z = kb_zone::step(self.layer().kb_zone, forward);
        for i in self.edit_layers() {
            self.layers[i].kb_zone = z;
            self.out.push(SynthEdit::Zone {
                layer: i as u8,
                leds: kb_zone::leds(z),
            });
        }
        // A wider zone keeps the octave; a layer back on the whole keyboard is pulled into range.
        let lim = Self::octave_limit(z);
        for i in self.edit_layers() {
            let o = self.layers[i].octave.clamp(-lim, lim);
            if o != self.layers[i].octave {
                self.layers[i].octave = o;
                self.out.push(SynthEdit::Param(
                    SynthTarget::Layer(i as u8),
                    SynthParam::Octave(o),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SynthParam;

    #[test]
    fn octave_range_is_one_octave_on_the_whole_keyboard_and_wider_in_a_zone() {
        assert_eq!(SynthUi::octave_limit(0), 1);
        assert_eq!(SynthUi::octave_limit(1), 3);
        let mut s = SynthUi::new();
        for _ in 0..4 {
            s.step_octave(1);
        }
        assert_eq!(s.layer().octave, 1);
        s.step_zone(true);
        for _ in 0..4 {
            s.step_octave(1);
        }
        assert_eq!(s.layer().octave, 3, "a zone allows more");
        s.layers[0].octave = 2;
        s.step_zone(false);
        s.take_edits();
        s.layers[0].octave = 2;
        s.step_octave(1);
        assert_eq!(
            s.layer().octave,
            2,
            "Octave Up never lowers a loaded +2 layer"
        );
        s.step_octave(-1);
        assert_eq!(s.layer().octave, 1);
        s.step_zone(true);
        s.layers[0].octave = 3;
        s.take_edits();
        s.take_edits();
        s.step_zone(false);
        assert_eq!((s.layer().kb_zone, s.layer().octave), (0, 1));
        assert!(s.take_edits().contains(&SynthEdit::Param(
            SynthTarget::Layer(0),
            SynthParam::Octave(1)
        )));
    }

    #[test]
    fn stepping_in_from_beyond_the_limit_moves_one_octave_and_section_edit_clamps_all() {
        let mut s = SynthUi::new();
        s.layers[0].octave = 3;
        s.step_octave(-1);
        assert_eq!(s.layer().octave, 2, "one octave, not a jump to +1");
        s.layers[0].octave = -3;
        s.step_octave(1);
        assert_eq!(s.layer().octave, -2);
        // SECTION EDIT: a sibling beyond the new limit is pulled in as well.
        s.section_edit = true;
        s.layers[0].octave = 0;
        s.layers[1].octave = 3;
        s.step_zone(true);
        s.take_edits();
        s.step_zone(false);
        assert_eq!(s.layers[1].octave, 1);
        assert!(s.take_edits().contains(&SynthEdit::Param(
            SynthTarget::Layer(1),
            SynthParam::Octave(1)
        )));
    }

    #[test]
    fn one_layer_without_section_edit() {
        let mut s = SynthUi::new();
        s.focus_layer(1);
        s.step_zone(true);
        assert_eq!(s.take_edits().len(), 1);
        assert_eq!(s.layers[0].kb_zone, 0);
        s.resend_osc();
        assert!(s
            .take_edits()
            .iter()
            .all(|e| matches!(e, SynthEdit::Param(SynthTarget::Layer(1), _))));
    }

    #[test]
    fn section_edit_moves_every_layer_to_the_zone_and_waveform() {
        let mut s = SynthUi::new();
        s.section_edit = true;
        s.focus_layer(1);
        s.layers[1].wave_idx = 3;
        s.step_zone(true);
        let zones: Vec<_> = s
            .take_edits()
            .into_iter()
            .filter_map(|e| match e {
                SynthEdit::Zone { layer, leds } => Some((layer, leds)),
                _ => None,
            })
            .collect();
        assert_eq!(zones.len(), 3);
        assert!(zones.iter().all(|z| z.1 == zones[0].1));
        assert!(s.layers.iter().all(|l| l.kb_zone == s.layers[1].kb_zone));
        s.resend_osc();
        let e = s.take_edits();
        assert!(s.layers.iter().all(|l| l.wave_idx == 3));
        for want in 0..3u8 {
            assert!(e.iter().any(|x| matches!(
                x,
                SynthEdit::Param(SynthTarget::Layer(l), SynthParam::OscMode(_)) if *l == want
            )));
        }
    }
}
