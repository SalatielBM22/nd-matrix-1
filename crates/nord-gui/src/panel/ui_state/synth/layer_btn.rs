//! Layer A/B/C buttons (manual p.27): focus, turn on / off, SUSTPED and PSTICK.

use super::SynthUi;
use crate::audio::SynthEdit;
use nord_core::engine::PSTICK_RANGE_LIST;

use nord_panel::behaviour::{resolve, Gesture, Trigger};

/// Scroll points that move the PSTICK/RNG list by one entry (same pitch as the dials).
const POINTS_PER_STEP: f32 = 24.0;

/// What a Layer button press asks the bay to do with the layer's ON state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerAction {
    None,
    Activate,
    Deactivate,
}

impl SynthUi {
    /// Layer A/B/C button (manual p.27). Tap focuses the layer (and turns it on, as a mouse cannot
    /// press two buttons at once); hold turns it off; Shift+A is SUSTPED, Shift+B is PSTICK.
    pub fn layer_button(
        &mut self,
        i: usize,
        g: Gesture,
        shift_held: bool,
        active: bool,
    ) -> LayerAction {
        let i = i.min(2);
        let t = if g == Gesture::Hold {
            Trigger::Hold
        } else {
            resolve(g, shift_held, i < 2)
        };
        match t {
            Trigger::Shifted if i == 0 => {
                self.sustped = !self.sustped;
                self.out.push(SynthEdit::Sustped(self.sustped));
                LayerAction::None
            }
            Trigger::Shifted => {
                // Manual p.28: PSTICK is for the selected layer.
                // SECTION EDIT applies it to every layer, like every other section-wide edit.
                let on = !self.pstick[self.focus.min(2)];
                for layer in self.edit_layers() {
                    self.pstick[layer] = on;
                    self.out.push(SynthEdit::PstickLayer {
                        layer: layer as u8,
                        on,
                    });
                }
                LayerAction::None
            }
            Trigger::Hold if active => LayerAction::Deactivate,
            Trigger::Hold => LayerAction::None,
            _ => {
                self.focus_layer(i);
                if active {
                    LayerAction::None
                } else {
                    LayerAction::Activate
                }
            }
        }
    }
}

impl SynthUi {
    /// PSTICK of the focused layer.
    pub fn pstick_on(&self) -> bool {
        self.pstick[self.focus.min(2)]
    }

    /// PSTICK/RNG bend range of the focused layer in semitones.
    pub fn pstick_range_now(&self) -> i8 {
        self.pstick_range[self.focus.min(2)]
    }

    /// PSTICK/RNG list (manual p.28): moves the focused layer's bend range `steps` entries along
    /// the firmware list `1, 2, 3, 4, 5, 7, 10, 12, -12, -24` semitones ([`PSTICK_RANGE_LIST`], the
    /// two negative entries invert the bend) and queues the edit when it changed. Returns whether
    /// it changed.
    pub fn pstick_range_step(&mut self, steps: i32) -> bool {
        let layer = self.focus.min(2);
        let list = &PSTICK_RANGE_LIST;
        let at = list
            .iter()
            .position(|&v| v == self.pstick_range[layer])
            .unwrap_or(1) as i32;
        let next = list[(at + steps).clamp(0, list.len() as i32 - 1) as usize];
        if next == self.pstick_range[layer] {
            return false;
        }
        for i in self.edit_layers() {
            self.pstick_range[i] = next;
            self.out.push(SynthEdit::PstickRange {
                layer: i as u8,
                semitones: next,
            });
        }
        true
    }

    /// Feeds mouse-wheel `points` over the PSTICK/RNG button (scroll up = larger range).
    pub fn pstick_range_scroll(&mut self, points: f32) -> bool {
        self.range_acc += points / POINTS_PER_STEP;
        let whole = self.range_acc.trunc();
        self.range_acc -= whole;
        whole != 0.0 && self.pstick_range_step(whole as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_steps_clamp_and_queue_one_edit_per_change() {
        let mut s = SynthUi::new();
        assert_eq!(s.pstick_range_now(), 2);
        assert!(s.pstick_range_step(3), "2 -> 3, 4, 5");
        assert_eq!(s.pstick_range_now(), 5);
        assert!(s.pstick_range_step(1));
        assert_eq!(s.pstick_range_now(), 7, "the hardware skips 6");
        assert!(s.pstick_range_step(-1));
        assert!(!s.pstick_range_step(0));
        assert!(s.pstick_range_step(100));
        assert_eq!(
            s.pstick_range_now(),
            -24,
            "past 12 the list continues with -12, -24"
        );
        assert!(!s.pstick_range_step(1), "already at the end of the list");
        assert!(s.pstick_range_step(-100));
        assert_eq!(s.pstick_range_now(), 1);
        assert_eq!(
            s.take_edits(),
            vec![
                SynthEdit::PstickRange {
                    layer: 0,
                    semitones: 5
                },
                SynthEdit::PstickRange {
                    layer: 0,
                    semitones: 7
                },
                SynthEdit::PstickRange {
                    layer: 0,
                    semitones: 5
                },
                SynthEdit::PstickRange {
                    layer: 0,
                    semitones: -24
                },
                SynthEdit::PstickRange {
                    layer: 0,
                    semitones: 1
                }
            ]
        );
    }

    #[test]
    fn the_inverted_entries_follow_twelve() {
        let mut s = SynthUi::new();
        assert!(s.pstick_range_step(6), "2 -> 3, 4, 5, 7, 10, 12");
        assert_eq!(s.pstick_range_now(), 12);
        assert!(s.pstick_range_step(1));
        assert_eq!(s.pstick_range_now(), -12);
        assert!(s.pstick_range_step(1));
        assert_eq!(s.pstick_range_now(), -24);
        assert!(s.pstick_range_step(-2));
        assert_eq!(s.pstick_range_now(), 12);
    }

    #[test]
    fn pstick_and_range_belong_to_the_selected_layer() {
        let mut s = SynthUi::new();
        s.focus_layer(2);
        s.layer_button(1, Gesture::Tap, true, true);
        assert_eq!(s.pstick, [true, true, false], "only layer C turned off");
        assert!(s.pstick_range_step(4), "2 -> 3, 4, 5, 7");
        assert_eq!(s.pstick_range, [2, 2, 7]);
        s.focus_layer(1);
        assert_eq!(s.pstick_range_now(), 2);
        assert_eq!(
            s.take_edits(),
            vec![
                SynthEdit::PstickLayer {
                    layer: 2,
                    on: false
                },
                SynthEdit::PstickRange {
                    layer: 2,
                    semitones: 7
                }
            ]
        );
    }

    #[test]
    fn section_edit_fans_the_pstick_switch_and_range_out_to_every_layer() {
        let mut s = SynthUi::new();
        s.section_edit = true;
        s.layer_button(1, Gesture::Tap, true, true);
        assert_eq!(s.pstick, [false; 3]);
        assert!(s.pstick_range_step(1));
        assert_eq!(s.pstick_range, [3; 3]);
        assert_eq!(s.take_edits().len(), 6);
    }

    #[test]
    fn scroll_points_accumulate_into_whole_steps() {
        let mut s = SynthUi::new();
        assert!(!s.pstick_range_scroll(10.0));
        assert!(s.pstick_range_scroll(14.0), "24 points make one step");
        assert_eq!(s.pstick_range_now(), 3);
        assert!(s.pstick_range_scroll(-48.0));
        assert_eq!(s.pstick_range_now(), 1);
    }

    #[test]
    fn layer_tap_focuses_and_activates() {
        let mut s = SynthUi::new();
        let a = s.layer_button(1, Gesture::Tap, false, false);
        assert_eq!((a, s.focus), (LayerAction::Activate, 1));
        let a = s.layer_button(2, Gesture::Tap, false, true);
        assert_eq!((a, s.focus), (LayerAction::None, 2));
    }

    #[test]
    fn layer_hold_turns_off_and_shift_selects_sustped_and_pstick() {
        let mut s = SynthUi::new();
        assert_eq!(
            s.layer_button(0, Gesture::Hold, false, true),
            LayerAction::Deactivate
        );
        assert_eq!(
            s.layer_button(0, Gesture::Hold, false, false),
            LayerAction::None
        );
        s.layer_button(0, Gesture::Tap, true, true);
        assert!(s.sustped);
        s.layer_button(1, Gesture::Tap, true, true);
        assert!(!s.pstick_on(), "starts On, the first Shift+B turns it Off");
        assert_eq!(
            s.take_edits(),
            vec![
                SynthEdit::Sustped(true),
                SynthEdit::PstickLayer {
                    layer: 0,
                    on: false
                }
            ]
        );
        s.layer_button(0, Gesture::Tap, true, true);
        assert_eq!(s.take_edits(), vec![SynthEdit::Sustped(false)]);
        assert_eq!(s.focus, 0, "shifted taps do not move the focus");
        // Layer C has no shifted function: a shifted tap is a plain tap.
        assert_eq!(
            s.layer_button(2, Gesture::Tap, true, true),
            LayerAction::None
        );
        assert_eq!(s.focus, 2);
    }
}
