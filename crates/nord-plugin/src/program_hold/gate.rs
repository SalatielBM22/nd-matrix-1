//! Per-parameter ownership inside a held group: the block sync writes an engine field only when the
//! host parameter behind it moved since the load, so one touched control does not put the other
//! values of its group back to the host's (TD-21).
//!
//! Real-time safe: a lookup is a binary search of the fixed table by parameter address, the flags
//! are relaxed atomics.

use super::{Entry, ProgramHold};
use nih_plug::prelude::{Param, ParamPtr};
use std::sync::atomic::Ordering::Relaxed;

/// Address of the parameter behind `ptr`, the sort key of the hold table.
pub(super) fn key(ptr: ParamPtr) -> usize {
    match ptr {
        ParamPtr::FloatParam(p) => p as usize,
        ParamPtr::IntParam(p) => p as usize,
        ParamPtr::BoolParam(p) => p as usize,
        ParamPtr::EnumParam(p) => p as usize,
    }
}

/// Words of a [`Driven`] set: room for 4096 parameters (a test checks the table fits).
const WORDS: usize = 64;

/// The parameters the host drove at one moment, by hold-table position. Fixed size, so the audio
/// thread records it without allocating.
#[derive(Clone, Copy)]
pub struct Driven([u64; WORDS]);

impl Default for Driven {
    fn default() -> Self {
        Self([0; WORDS])
    }
}

impl Driven {
    fn has(&self, i: usize) -> bool {
        self.0.get(i / 64).is_some_and(|w| w & (1 << (i % 64)) != 0)
    }

    pub fn add(&mut self, other: &Driven) {
        for (w, o) in self.0.iter_mut().zip(other.0) {
            *w |= o;
        }
    }
}

/// What a sync function asks before it writes a field.
#[derive(Clone, Copy)]
pub struct Gate<'a> {
    hold: Option<&'a ProgramHold>,
    /// Set for a replay: exactly these parameters drive, whatever is held by now.
    only: Option<&'a Driven>,
}

impl<'a> Gate<'a> {
    /// Writes everything: no program to protect.
    pub const OPEN: Gate<'static> = Gate {
        hold: None,
        only: None,
    };

    pub fn new(hold: &'a ProgramHold) -> Self {
        Gate {
            hold: Some(hold),
            only: None,
        }
    }

    /// The parameters recorded in `driven` drive, and no others.
    pub fn replay(hold: &'a ProgramHold, driven: &'a Driven) -> Self {
        Gate {
            hold: Some(hold),
            only: Some(driven),
        }
    }

    /// The host drives `param`: not held, or moved since the load.
    pub fn open<P: Param>(&self, param: &P) -> bool {
        let ptr = param.as_ptr();
        self.hold.is_none_or(|h| match self.only {
            Some(set) => h.position(ptr).is_none_or(|i| set.has(i)),
            None => h.drives(ptr),
        })
    }

    /// Calls `write` with the value of `param` when the host drives it.
    pub fn with<P: Param>(&self, param: &P, write: impl FnOnce(P::Plain)) {
        if self.open(param) {
            write(param.modulated_plain_value());
        }
    }
}

impl ProgramHold {
    fn position(&self, ptr: ParamPtr) -> Option<usize> {
        let table = self.moved.table.get()?;
        table.binary_search_by_key(&key(ptr), |e| e.key).ok()
    }

    pub(super) fn entry(&self, ptr: ParamPtr) -> Option<&Entry> {
        self.moved.table.get()?.get(self.position(ptr)?)
    }

    /// Which parameters of the groups in `mask` the host drives now. Allocates nothing.
    pub fn driven(&self, mask: u32) -> Driven {
        let mut set = Driven::default();
        let table = self.moved.table.get().into_iter().flat_map(|t| t.iter());
        for (i, e) in table.enumerate() {
            let bit = e.group.bit();
            let drives = self.held.load(Relaxed) & bit == 0 || e.moved.load(Relaxed);
            if mask & bit != 0 && drives {
                if let Some(w) = set.0.get_mut(i / 64) {
                    *w |= 1 << (i % 64);
                }
            }
        }
        set
    }

    /// The host drives the parameter behind `ptr`. An unknown parameter is always the host's.
    pub fn drives(&self, ptr: ParamPtr) -> bool {
        if self.bypass.load(Relaxed) {
            return true;
        }
        let Some(e) = self.entry(ptr) else {
            return true;
        };
        self.held.load(Relaxed) & e.group.bit() == 0 || e.moved.load(Relaxed)
    }

    /// The editor wrote `id`: the host drives it from now on, even when the value equals the one
    /// it had at the load.
    pub fn arm_param(&self, id: &str) {
        let Some(e) = self
            .moved
            .table
            .get()
            .and_then(|t| t.iter().find(|e| e.id == id))
        else {
            return;
        };
        if self.held.load(Relaxed) & e.group.bit() == 0 {
            return;
        }
        e.moved.store(true, Relaxed);
        self.armed.fetch_or(e.group.bit(), Relaxed);
        self.moved_levels.fetch_or(e.level, Relaxed);
    }

    /// Runs `sync` with every parameter driving the engine. For a freshly built engine, so the
    /// settings no program stores reach it before the program goes on top.
    pub fn unheld<R>(&self, sync: impl FnOnce() -> R) -> R {
        self.bypass.store(true, Relaxed);
        let out = sync();
        self.bypass.store(false, Relaxed);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::Group;
    use super::*;
    use crate::params::Stage4Params;
    use std::sync::Arc;

    #[test]
    fn a_replay_drives_what_was_driven_then_whatever_is_held_now() {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        let h = &p.program_hold;
        assert!(h.moved.table.get().unwrap().len() <= WORDS * 64);
        h.hold(Group::PROGRAM);
        h.set_test_value("drawbar_1_16", 0.0);
        h.observe();
        let driven = h.driven(Group::Organ.bit());
        h.hold(Group::PROGRAM); // forgets the move
        assert!(!Gate::new(h).open(&p.drawbar_1_16));
        let replay = Gate::replay(h, &driven);
        assert!(replay.open(&p.drawbar_1_16));
        assert!(!replay.open(&p.drawbar_3_8));
    }

    #[test]
    fn only_the_moved_parameter_of_a_held_group_is_the_hosts() {
        let p = Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        let h = &p.program_hold;
        let gate = Gate::new(h);
        assert!(gate.open(&p.drawbar_1_16), "nothing held");
        h.hold(Group::PROGRAM);
        assert!(!gate.open(&p.drawbar_1_16));
        h.set_test_value("drawbar_1_16", 0.0);
        h.observe();
        assert!(gate.open(&p.drawbar_1_16));
        assert!(!gate.open(&p.drawbar_3_8), "same group, not moved");
        assert!(Gate::OPEN.open(&p.drawbar_3_8));
        h.unheld(|| assert!(gate.open(&p.drawbar_3_8)));
        assert!(!gate.open(&p.drawbar_3_8));
        h.arm_param("drawbar_3_8");
        assert!(gate.open(&p.drawbar_3_8), "an editor write");
    }
}
