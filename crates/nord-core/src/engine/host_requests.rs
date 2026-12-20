//! Requests the audio thread hands to the host: a Program Change received on the Global channel
//! (manual p.56-57) and Program Up / Down steps from the pedals and foot switches (p.60-61).
//!
//! The engine does not own the program list, so the audio thread posts into a lock-free mailbox
//! that lives in the [`TelemetryCell`] (already shared with the UI thread) and the host polls it
//! once per frame. Posting and taking never allocate or lock. A newer Program Change replaces an
//! older one that was not taken yet; steps accumulate.
//! Spec: `docs/specs/midi-and-control.md` section 2b.

use super::midi_menu::ProgramRequest;
use super::*;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

const VALID: u32 = 1 << 31;
const BANK_SELECTED: u32 = 1 << 30;

/// Lock-free mailbox (one writer: the audio thread, one reader: the host).
#[derive(Debug, Default)]
pub struct HostRequests {
    program: AtomicU32,
    step: AtomicI32,
}

impl HostRequests {
    /// Posts a Program Change (replaces an untaken one).
    pub fn post_program(&self, r: ProgramRequest) {
        let word = VALID
            | if r.bank_selected { BANK_SELECTED } else { 0 }
            | u32::from(r.bank_msb & 0x7F) << 16
            | u32::from(r.bank_lsb & 0x7F) << 8
            | u32::from(r.program & 0x7F);
        self.program.store(word, Ordering::Release);
    }

    /// The posted Program Change, once.
    pub fn take_program(&self) -> Option<ProgramRequest> {
        let w = self.program.swap(0, Ordering::AcqRel);
        (w & VALID != 0).then_some(ProgramRequest {
            bank_msb: (w >> 16) as u8 & 0x7F,
            bank_lsb: (w >> 8) as u8 & 0x7F,
            program: w as u8 & 0x7F,
            bank_selected: w & BANK_SELECTED != 0,
        })
    }

    /// Adds net Program Up (`+`) / Down (`-`) presses.
    pub fn post_step(&self, delta: i32) {
        if delta != 0 {
            self.step.fetch_add(delta, Ordering::AcqRel);
        }
    }

    /// The net steps posted since the last call.
    pub fn take_step(&self) -> i32 {
        self.step.swap(0, Ordering::AcqRel)
    }
}

impl Stage4Engine {
    /// Moves the pending Program Change and Program Up / Down presses into the attached mailbox
    /// (`attach_telemetry`). Without a mailbox they stay queued for `take_program_change` /
    /// `pedals.take_program_step`. Call once per block, audio-thread safe.
    pub fn forward_host_requests(&mut self) {
        let Some(cell) = self.telemetry_out.cell().map(Arc::clone) else {
            return;
        };
        let mailbox = cell.requests();
        if let Some(r) = self.take_program_change() {
            mailbox.post_program(r);
        }
        mailbox.post_step(i32::from(self.pedals.take_program_step()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_keeps_the_newest_program_and_sums_steps() {
        let m = HostRequests::default();
        assert_eq!(m.take_program(), None);
        let r = |program| ProgramRequest {
            bank_msb: 2,
            bank_lsb: 3,
            program,
            bank_selected: true,
        };
        m.post_program(r(5));
        m.post_program(r(9));
        assert_eq!(m.take_program(), Some(r(9)));
        assert_eq!(m.take_program(), None);
        m.post_step(1);
        m.post_step(1);
        m.post_step(-1);
        assert_eq!(m.take_step(), 1);
        assert_eq!(m.take_step(), 0);
    }

    #[test]
    fn engine_forwards_program_change_and_pedal_steps_to_the_cell() {
        let mut e = Stage4Engine::new(48_000.0);
        let cell = Arc::new(TelemetryCell::new());
        e.forward_host_requests();
        e.handle_midi(MidiEvent::ProgramChange {
            channel: 0,
            program: 7,
        });
        // Without a mailbox the request stays queued.
        e.forward_host_requests();
        e.attach_telemetry(Arc::clone(&cell));
        e.forward_host_requests();
        assert_eq!(cell.requests().take_program().map(|r| r.program), Some(7));
        e.pedals
            .triple
            .set_func(TripleUnit::Tp2, TriplePedal::Left, TripleFunc::ProgramUp);
        e.triple_pedal(TripleUnit::Tp2, TriplePedal::Left, 127);
        e.forward_host_requests();
        assert_eq!(cell.requests().take_step(), 1);
    }
}
