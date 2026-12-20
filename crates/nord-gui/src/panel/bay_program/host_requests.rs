//! Requests from the audio thread that move the Program area: a Program Change received on the
//! Global channel and Program Up / Down from pedals and foot switches (manual p.56-57, p.60-61).
//!
//! The engine posts them into the telemetry mailbox (`nord_core::engine::HostRequests`); the
//! library poll (`library/poll.rs`) takes them once per frame and calls the methods below. Each
//! returns the `AudioCommand`s to send, like the other navigation methods.

use super::store::{ProgLoc, PER_BANK, TOTAL};
use crate::audio::AudioCommand;
use crate::panel::ui_state::ProgramUi;
use nord_core::engine::ProgramRequest;

/// Program numbers per Bank Select LSB step (a Program Change carries `0..=127`).
pub const PC_PER_LSB: u16 = 128;

/// What a received Program Change selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcTarget {
    /// A program location.
    Program(ProgLoc),
    /// Live slot `0..8`.
    Live(u8),
}

/// Maps a Program Change to its target (manual p.56-57).
///
/// MSB 0 selects the Program bank and MSB 1 the Live bank; the Preset Library banks (MSB 2-4)
/// are not loaded by Program Change yet and give `None`. The flat location is
/// `LSB * 128 + program` (LSB `0..=3` for the Program bank, 512 locations). `ASSUMED`: the
/// manual gives the LSB range, not this arithmetic; it is the only layout in which the 512
/// locations of the standalone library fit LSB `0..=3` and `0..=127`. A Program Change with no
/// Bank Select before it acts in the currently selected 128-location bank `current`.
pub fn pc_target(req: ProgramRequest, current: ProgLoc) -> Option<PcTarget> {
    match req.bank_msb {
        0 => {
            let block = if req.bank_selected {
                u16::from(req.bank_lsb.min(3))
            } else {
                current.index() / PC_PER_LSB
            };
            let index = block * PC_PER_LSB + u16::from(req.program);
            (index < TOTAL).then(|| PcTarget::Program(ProgLoc::from_index(index)))
        }
        1 if req.program < 8 => Some(PcTarget::Live(req.program)),
        _ => None,
    }
}

/// Bank Select MSB / LSB and Program Change number that name flat location `index`.
pub fn pc_for_index(index: u16) -> (u8, u8, u8) {
    let index = index % TOTAL;
    (0, (index / PC_PER_LSB) as u8, (index % PC_PER_LSB) as u8)
}

impl ProgramUi {
    /// A Program Change arrived on the Global channel.
    pub fn apply_program_change(&mut self, req: ProgramRequest) -> Vec<AudioCommand> {
        match pc_target(req, self.loc) {
            Some(PcTarget::Program(loc)) => {
                self.screen = super::model::Screen::Home;
                let cmds = self.select_loc(loc);
                self.quiet_pc = Some(loc.index());
                cmds
            }
            Some(PcTarget::Live(slot)) => {
                self.live_armed = true;
                self.live_select(slot + 1)
            }
            None => Vec::new(),
        }
    }

    /// Program Up (`+`) / Down (`-`) presses from a pedal or foot switch: steps the location. The
    /// step wraps over the 512 locations, last to first (`ASSUMED`: the manual does not say what
    /// Program Up does on the last program; `ProgLoc::step` wraps for the PROGRAM dial too).
    pub fn step_program(&mut self, delta: i32) -> Vec<AudioCommand> {
        if delta == 0 {
            return Vec::new();
        }
        let loc = self.loc.step(delta);
        self.screen = super::model::Screen::Home;
        self.select_loc(loc)
    }
}

/// Locations per bank, re-exported for the tests of the mapping.
const _: () = assert!(PER_BANK * 2 == PC_PER_LSB);

#[cfg(test)]
mod tests {
    use super::*;

    fn req(msb: u8, lsb: u8, program: u8, bank_selected: bool) -> ProgramRequest {
        ProgramRequest {
            bank_msb: msb,
            bank_lsb: lsb,
            program,
            bank_selected,
        }
    }

    #[test]
    fn program_bank_uses_lsb_blocks_of_128() {
        let cur = ProgLoc::default();
        let t = pc_target(req(0, 2, 5, true), cur);
        assert_eq!(t, Some(PcTarget::Program(ProgLoc::from_index(2 * 128 + 5))));
        assert_eq!(
            pc_target(req(0, 9, 0, true), cur),
            Some(PcTarget::Program(ProgLoc::from_index(3 * 128))),
            "LSB above 3 clamps to the last Program bank"
        );
    }

    #[test]
    fn a_program_change_without_bank_select_stays_in_the_current_bank() {
        let cur = ProgLoc::from_index(300); // block 2
        assert_eq!(
            pc_target(req(0, 0, 7, false), cur),
            Some(PcTarget::Program(ProgLoc::from_index(2 * 128 + 7)))
        );
    }

    #[test]
    fn live_bank_and_unsupported_banks() {
        let cur = ProgLoc::default();
        assert_eq!(pc_target(req(1, 0, 3, true), cur), Some(PcTarget::Live(3)));
        assert_eq!(
            pc_target(req(1, 0, 8, true), cur),
            None,
            "only 8 Live slots"
        );
        for msb in 2..=4 {
            assert_eq!(pc_target(req(msb, 0, 1, true), cur), None, "msb {msb}");
        }
    }

    #[test]
    fn pc_for_index_inverts_the_mapping() {
        for index in [0u16, 127, 128, 300, TOTAL - 1] {
            let (msb, lsb, program) = pc_for_index(index);
            let t = pc_target(req(msb, lsb, program, true), ProgLoc::default());
            assert_eq!(t, Some(PcTarget::Program(ProgLoc::from_index(index))));
        }
    }

    #[test]
    fn received_program_change_selects_and_marks_the_echo_guard() {
        let mut u = ProgramUi::default();
        let cmds = u.apply_program_change(req(0, 1, 10, true));
        assert!(cmds.is_empty(), "no archive open: the request is queued");
        assert_eq!(u.loc, ProgLoc::from_index(128 + 10));
        assert_eq!(u.quiet_pc, Some(128 + 10));
        u.apply_program_change(req(0, 0, 0, false));
        assert_eq!(u.loc, ProgLoc::from_index(128), "same bank, no Bank Select");
        // A manual selection after a mark whose load never came drops the stale mark.
        u.select_loc(ProgLoc::from_index(5));
        assert_eq!(u.quiet_pc, None);
    }

    #[test]
    fn pedal_steps_move_the_location_and_wrap() {
        let mut u = ProgramUi::default();
        u.step_program(1);
        assert_eq!(u.loc.index(), 1);
        u.step_program(-2);
        assert_eq!(u.loc.index(), TOTAL - 1);
        let before = u.loc;
        assert!(u.step_program(0).is_empty());
        assert_eq!(u.loc, before);
    }

    #[test]
    fn live_program_change_recalls_the_slot() {
        let mut u = ProgramUi::default();
        u.apply_program_change(req(1, 0, 2, true));
        assert_eq!(u.title, "Live 3");
    }
}
