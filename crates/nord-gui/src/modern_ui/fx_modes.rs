//! Rack power and GROUP / GLOBAL modes of the modern effects bay's tabs.
//!
//! The bay has the tabs `Org`, `Pno`, `Syn`, `Glb`, `Grp P`, `Grp S` (`fx_focus` `0..=5`,
//! [`super::fx_focus`]). The classic panel shares settings with Shift + FX FOCUS (GROUP) and
//! Shift + On of Delay / Compressor / Reverb (GLOBAL), manual p.48 (`FxUi::toggle_group`,
//! `FxUi::toggle_global`). A tab is a mode here, so selecting it turns the mode on and
//! selecting another tab turns it off:
//!
//! | Tab | Mode while selected | Source slot |
//! |---|---|---|
//! | `Glb` | GLOBAL of Delay, Compressor and Reverb | Organ (slot 0, the tab's edit slot) |
//! | `Grp P` | Piano GROUP | the Piano layer in focus |
//! | `Grp S` | Synth GROUP | Synth A (slot 3, the tab's edit slot) |
//!
//! ASSUMED: the manual (p.48) describes the gestures, not these tabs; this carries the classic
//! panel's behaviour onto them. Leaving a tab keeps the copied values (as the classic toggle does).

use crate::audio::{AudioCommand, AudioHandle, FxEdit, FxFlag, FX_SLOTS};
use crate::modern_ui::fx_focus::modern_fx_slot;
use crate::panel::ui_state::fx::{FocusSection, Unit};
use crate::panel::Stage4PanelState;

/// Tab index of `Glb`, `Grp P`, `Grp S`.
pub const TAB_GLB: usize = 3;
pub const TAB_GRP_P: usize = 4;
pub const TAB_GRP_S: usize = 5;

/// FX slots (`0` Organ, `1..=2` Piano, `3..=5` Synth) whose rack power the tab's button drives.
pub fn rack_slots(fx_focus: usize, piano_b: bool) -> std::ops::Range<usize> {
    match fx_focus {
        TAB_GLB => 0..6,
        TAB_GRP_P => 1..3,
        TAB_GRP_S => 3..6,
        f => {
            let s = usize::from(modern_fx_slot(f, piano_b));
            s..s + 1
        }
    }
}

/// `true` when the Layer Effects section is on: every rack is on.
pub fn racks_on(state: &Stage4PanelState) -> bool {
    (0..FX_SLOTS).all(|s| state.fx_ui.chains[s].rack_on)
}

/// ON button of the Layer Effects section: manual p.10 says it "bypasses all effects", so it sets
/// every rack (all six chains), not only the tab in view. Returns the edits to send (issue #967:
/// switching one tab off left the other layers' reverb sounding).
pub fn set_racks(state: &mut Stage4PanelState, on: bool) -> Vec<FxEdit> {
    (0..FX_SLOTS)
        .map(|s| {
            state.fx_ui.chains[s].rack_on = on;
            FxEdit::Flag {
                slot: s as u8,
                param: FxFlag::RackOn,
                on,
            }
        })
        .collect()
}

/// Turns the mode of `tab` on or off. Returns the edits to send.
fn set_mode(state: &mut Stage4PanelState, tab: usize, on: bool) -> Vec<FxEdit> {
    let ui = &mut state.fx_ui;
    let mut out = Vec::new();
    match tab {
        TAB_GLB => {
            for unit in [Unit::Delay, Unit::Comp, Unit::Reverb] {
                if ui.global_of(unit).is_some() != on {
                    out.extend(ui.toggle_global(unit, 0));
                }
            }
        }
        TAB_GRP_P | TAB_GRP_S => {
            let (section, slot) = if tab == TAB_GRP_P {
                (FocusSection::Piano, 1 + usize::from(ui.piano_b))
            } else {
                (FocusSection::Synth, 3)
            };
            if ui.group_of(section).is_some() != on {
                out.extend(ui.toggle_group(section, slot));
            }
        }
        _ => {}
    }
    out
}

/// Another control (the Organ / Piano / Synth FX chips) is about to change the focus: leaves the mode
/// of the current tab, so GROUP / GLOBAL never outlive the tab. Returns the edits to send.
pub fn leave_modes(state: &mut Stage4PanelState) -> Vec<FxEdit> {
    let tab = state.fx_focus;
    set_mode(state, tab, false)
}

/// Sends the edits the queue refused earlier, oldest first; stops at the first refusal.
pub fn flush_with(state: &mut Stage4PanelState, send: &mut dyn FnMut(AudioCommand) -> bool) {
    let pending = &mut state.fx_ui.pending_edits;
    let sent = pending
        .iter()
        .take_while(|e| send(AudioCommand::Fx((*e).clone())))
        .count();
    pending.drain(..sent);
}

/// Queues `edits` behind any refused ones and sends what the audio queue takes. The UI flags are
/// already changed, so a refused edit is kept and retried ([`flush`], every frame) instead of lost.
pub fn send_edits(state: &mut Stage4PanelState, audio: &AudioHandle, edits: Vec<FxEdit>) {
    state.fx_ui.pending_edits.extend(edits);
    flush(state, audio);
}

/// Retries the refused edits ([`flush_with`] on the audio handle).
pub fn flush(state: &mut Stage4PanelState, audio: &AudioHandle) {
    if !state.fx_ui.pending_edits.is_empty() {
        flush_with(state, &mut |c| audio.send_command(c));
    }
}

/// [`leave_modes`] and send its edits.
pub fn leave_modes_and_send(state: &mut Stage4PanelState, audio: &AudioHandle) {
    let edits = leave_modes(state);
    send_edits(state, audio, edits);
}

/// A tab was pressed: leaves the mode of the old tab, enters the mode of the new one. Pressing
/// the tab of the active mode again leaves it for its section's tab (`Glb` to `Org`, `Grp P` to
/// `Pno`, `Grp S` to `Syn`). Returns the edits to send.
pub fn select_tab(state: &mut Stage4PanelState, tab: usize) -> Vec<FxEdit> {
    let old = state.fx_focus;
    let tab = match (old == tab, tab) {
        (true, TAB_GLB) => 0,
        (true, TAB_GRP_P) => 1,
        (true, TAB_GRP_S) => 2,
        _ => tab,
    };
    let mut out = if old == tab {
        Vec::new()
    } else {
        set_mode(state, old, false)
    };
    state.fx_focus = tab;
    out.extend(set_mode(state, tab, true));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sharing(state: &Stage4PanelState) -> nord_core::engine::FxSharing {
        state.fx_ui.sharing()
    }

    #[test]
    fn glb_tab_turns_global_on_for_delay_comp_reverb_from_the_organ_and_leaving_turns_it_off() {
        let mut s = Stage4PanelState::default();
        let e = select_tab(&mut s, TAB_GLB);
        assert!(e.iter().all(|x| matches!(x, FxEdit::Sharing(_))));
        let sh = sharing(&s);
        assert_eq!(
            (sh.delay_global, sh.comp_global, sh.reverb_global),
            (Some(0), Some(0), Some(0))
        );
        select_tab(&mut s, 2);
        let sh = sharing(&s);
        assert_eq!(
            (sh.delay_global, sh.comp_global, sh.reverb_global),
            (None, None, None)
        );
    }

    #[test]
    fn group_tabs_toggle_the_sections_group_mode() {
        let mut s = Stage4PanelState::default();
        s.fx_ui.piano_b = true;
        select_tab(&mut s, TAB_GRP_P);
        assert_eq!(
            sharing(&s).piano_group,
            Some(3),
            "Piano B (chain 3) in focus is the source"
        );
        select_tab(&mut s, TAB_GRP_S);
        let sh = sharing(&s);
        assert_eq!(
            (sh.piano_group, sh.synth_group),
            (None, Some(4)),
            "chain of slot 3"
        );
        select_tab(&mut s, 0);
        assert!(!sharing(&s).any());
    }

    #[test]
    fn pressing_the_active_mode_tab_again_leaves_it() {
        let mut s = Stage4PanelState::default();
        select_tab(&mut s, TAB_GRP_S);
        select_tab(&mut s, TAB_GRP_S);
        assert_eq!(s.fx_focus, 2, "back on Syn");
        assert!(!sharing(&s).any());
    }

    #[test]
    fn leaving_by_another_control_turns_the_mode_off() {
        let mut s = Stage4PanelState::default();
        select_tab(&mut s, TAB_GRP_S);
        assert!(sharing(&s).synth_group.is_some());
        let e = leave_modes(&mut s);
        assert_eq!(e.len(), 1);
        assert!(!sharing(&s).any());
        assert!(leave_modes(&mut s).is_empty(), "nothing left to leave");
    }

    #[test]
    fn edits_the_queue_refuses_are_kept_and_sent_in_order_later() {
        let mut s = Stage4PanelState::default();
        let edits = select_tab(&mut s, TAB_GLB);
        s.fx_ui.pending_edits.extend(edits);
        let n = s.fx_ui.pending_edits.len();
        assert!(n > 0);
        // A full queue: nothing goes, nothing is lost.
        flush_with(&mut s, &mut |_| false);
        assert_eq!(s.fx_ui.pending_edits.len(), n);
        // The queue takes two, then refuses again.
        let mut taken = 0;
        flush_with(&mut s, &mut |_| {
            taken += 1;
            taken <= 2
        });
        assert_eq!(s.fx_ui.pending_edits.len(), n - 2);
        flush_with(&mut s, &mut |_| true);
        assert!(s.fx_ui.pending_edits.is_empty());
    }

    #[test]
    fn plain_tabs_change_no_sharing() {
        let mut s = Stage4PanelState::default();
        for t in [1, 2, 0] {
            assert!(select_tab(&mut s, t).is_empty());
        }
    }

    #[test]
    fn power_button_bypasses_every_rack_whatever_the_tab() {
        for tab in [0, 1, TAB_GLB, TAB_GRP_P, TAB_GRP_S] {
            let mut s = Stage4PanelState {
                fx_focus: tab,
                ..Default::default()
            };
            let e = set_racks(&mut s, false);
            assert_eq!(e.len(), FX_SLOTS, "tab {tab}");
            assert!(!racks_on(&s));
            assert!(s.fx_ui.chains.iter().all(|c| !c.rack_on), "tab {tab}");
            set_racks(&mut s, true);
            assert!(racks_on(&s) && s.fx_ui.chains.iter().all(|c| c.rack_on));
        }
    }

    #[test]
    fn one_bypassed_rack_means_the_section_reads_as_off() {
        let mut s = Stage4PanelState::default();
        s.fx_ui.chains[4].rack_on = false;
        assert!(!racks_on(&s));
    }

    #[test]
    fn rack_slots_are_valid_chains() {
        for f in 0..8 {
            for b in [false, true] {
                assert!(rack_slots(f, b).all(|s| s < crate::audio::FX_SLOTS));
            }
        }
    }
}
