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

/// What a sync function asks before it writes a field.
#[derive(Clone, Copy)]
pub struct Gate<'a>(Option<&'a ProgramHold>);

impl<'a> Gate<'a> {
    /// Writes everything: no program to protect.
    pub const OPEN: Gate<'static> = Gate(None);

    pub fn new(hold: &'a ProgramHold) -> Self {
        Gate(Some(hold))
    }

    /// The host drives `param`: not held, or moved since the load.
    pub fn open<P: Param>(&self, param: &P) -> bool {
        self.0.is_none_or(|h| h.drives(param.as_ptr()))
    }

    /// Calls `write` with the value of `param` when the host drives it.
    pub fn with<P: Param>(&self, param: &P, write: impl FnOnce(P::Plain)) {
        if self.open(param) {
            write(param.modulated_plain_value());
        }
    }
}

impl ProgramHold {
    pub(super) fn entry(&self, ptr: ParamPtr) -> Option<&Entry> {
        let table = self.moved.table.get()?;
        let at = table.binary_search_by_key(&key(ptr), |e| e.key).ok()?;
        table.get(at)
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
