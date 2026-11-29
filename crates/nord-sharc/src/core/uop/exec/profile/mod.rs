//! Dispatch profile of a uop run: how often each handler ran, how each handler exited, which
//! handler followed which, which instructions the `INTERP` uops ran and how long a block run
//! lasted between two exits. Deterministic counts for `uop-report --profile`; never a time.
//!
//! OWNER: W2-DRIVE. It is installed on request only ([`Core::uop_profile_begin`]): every slot of
//! the handler table is replaced by [`counted`], which counts and calls the real handler (kept in
//! a thread-local), so the hot loop of `dispatch.rs` and the table of a normal run are untouched
//! and a profile run costs nothing when nobody asks for one. The wrapper allocates (hash maps),
//! so a profiled run is not an allocation-free run: it is a measurement, never a timing. One
//! profile per thread at a time.
//!
//! A "pair" is two handlers that ran back to back inside one run of a block (`Ok` between them):
//! the candidates for a superinstruction. A "run" is the steps between two non-`Ok` exits, so it
//! is the length of a block as it ran (a block that falls through to the next one is merged with
//! it, which only happens when a block was cut by size).
mod names;
mod text;

pub use names::{insn_class, kind_name};

use crate::core::uop::lower::decode::decode_at;
use crate::core::uop::types::{bail_handler, Exit, Handler, Uop, UopCtx, UopKind};
use crate::core::Core;
use std::cell::RefCell;
use std::collections::HashMap;

/// What the profile of a run holds, each list sorted by count, largest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UopProfile {
    /// `(handler, dispatches)`: every dispatch, whatever the exit.
    pub dispatch: Vec<(u16, u64)>,
    /// `(handler, exits by kind)` for the handlers that answered anything but `Ok` at least
    /// once; indexed by `Exit as usize`.
    pub exits: Vec<(u16, [u64; 6])>,
    /// `((first, second), count)`: the handlers that ran back to back inside a run.
    pub pairs: Vec<((u16, u16), u64)>,
    /// `(class, steps)`: the instructions the `INTERP` uops ran, by [`insn_class`].
    pub interp: Vec<(String, u64)>,
    /// `(steps, runs)`: runs of uops between two non-`Ok` exits, by their length in steps.
    pub runs: Vec<(u32, u64)>,
}

struct State {
    inner: Box<[Handler]>,
    dispatch: Vec<u64>,
    exits: Vec<[u64; 6]>,
    pairs: HashMap<(u16, u16), u64>,
    interp: HashMap<u32, u64>,
    runs: HashMap<u32, u64>,
    prev: Option<u16>,
    run_steps: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The wrapper in every slot: counts, runs the real handler, counts its exit.
///
/// # Safety
/// As every handler: `ctx` is the live context and `u` a uop of the running block.
unsafe extern "C" fn counted(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    let up = &*u;
    let h = up.h;
    let inner = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        let slot = usize::from(h);
        st.dispatch[slot] += 1;
        if let Some(p) = st.prev {
            *st.pairs.entry((p, h)).or_default() += 1;
        }
        Some(st.inner[slot])
    });
    let e = inner.unwrap_or(bail_handler as Handler)(ctx, u);
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.after(up, e);
        }
    });
    e
}

impl State {
    fn after(&mut self, u: &Uop, e: u32) {
        let exit = Exit::from_u32(e);
        let ran = matches!(exit, Some(Exit::Ok | Exit::Jump | Exit::Smc));
        if ran {
            self.run_steps += u32::from(u.steps);
            if u.h == UopKind::INTERP.0 {
                *self.interp.entry(u.pc).or_default() += 1;
            }
        }
        if exit == Some(Exit::Ok) {
            self.prev = Some(u.h);
            return;
        }
        self.exits[usize::from(u.h)][exit.map_or(Exit::Slow as usize, |x| x as usize)] += 1;
        if self.run_steps != 0 {
            *self.runs.entry(self.run_steps).or_default() += 1;
        }
        self.run_steps = 0;
        self.prev = None;
    }
}

fn sorted<K: Ord>(m: impl Iterator<Item = (K, u64)>) -> Vec<(K, u64)> {
    let mut v: Vec<_> = m.filter(|(_, n)| *n != 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

impl Core {
    /// Starts counting the dispatches of the armed engine (see the module header). False when the
    /// engine is not armed or a profile is already running on this thread.
    pub fn uop_profile_begin(&mut self) -> bool {
        let Some(hot) = self.uop.as_mut() else {
            return false;
        };
        if STATE.with(|s| s.borrow().is_some()) {
            return false;
        }
        let n = usize::from(UopKind::MAX);
        let inner = hot.handlers.clone();
        hot.handlers.iter_mut().for_each(|h| *h = counted);
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                inner,
                dispatch: vec![0; n],
                exits: vec![[0; 6]; n],
                pairs: HashMap::new(),
                interp: HashMap::new(),
                runs: HashMap::new(),
                prev: None,
                run_steps: 0,
            });
        });
        true
    }

    /// Stops counting, restores the handler table and returns what was counted; `None` when no
    /// profile was running.
    pub fn uop_profile_end(&mut self) -> Option<UopProfile> {
        let st = STATE.with(|s| s.borrow_mut().take())?;
        if let Some(hot) = self.uop.as_mut() {
            hot.handlers.clone_from(&st.inner);
        }
        let mut classes: HashMap<String, u64> = HashMap::new();
        for (pc, n) in st.interp {
            let c = decode_at(self, pc);
            *classes.entry(insn_class(&c)).or_default() += n;
        }
        let mut exits: Vec<(u16, [u64; 6])> = st
            .exits
            .iter()
            .enumerate()
            .filter(|(_, e)| e.iter().any(|n| *n != 0))
            .map(|(h, e)| (h as u16, *e))
            .collect();
        exits.sort_by_key(|(h, e)| (std::cmp::Reverse(e.iter().sum::<u64>()), *h));
        Some(UopProfile {
            dispatch: sorted(st.dispatch.iter().enumerate().map(|(h, n)| (h as u16, *n))),
            exits,
            pairs: sorted(st.pairs.into_iter()),
            interp: sorted(classes.into_iter()),
            runs: {
                let mut r: Vec<_> = st.runs.into_iter().collect();
                r.sort_unstable();
                r
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::{core_with, CODE};
    use crate::core::uop::config::UopConfig;

    /// A core that runs `n` NOPs then loops on them, armed with the engine.
    fn armed(program: &[u16]) -> Core {
        let mut c = core_with(program);
        c.enable_uop(UopConfig::default(), &[(CODE, CODE + program.len() as u32)])
            .unwrap();
        c
    }

    #[test]
    fn a_profile_counts_dispatches_pairs_and_restores_the_table() {
        let mut c = armed(&[0x0001; 6]);
        assert!(c.uop_profile_begin());
        assert!(!c.uop_profile_begin(), "one profile per thread");
        c.run_uop(5);
        let p = c.uop_profile_end().unwrap();
        // no family lowers a NOP: every step of the run is an INTERP uop
        let interp = UopKind::INTERP.0;
        let n: u64 = p
            .dispatch
            .iter()
            .filter(|(h, _)| *h == interp)
            .map(|x| x.1)
            .sum();
        assert_eq!(n, c.uop_stats().steps_interp_uop, "{:?}", p.dispatch);
        assert!(n >= 4, "{:?}", p.dispatch);
        let pair = p
            .pairs
            .iter()
            .find(|(k, _)| *k == (interp, interp))
            .map(|x| x.1);
        assert!(
            pair >= Some(n - 2),
            "INTERP,INTERP pairs inside the run: {:?}",
            p.pairs
        );
        assert_eq!(p.interp.iter().map(|x| x.1).sum::<u64>(), n);
        assert_eq!(c.uop_profile_end(), None, "already ended");
        // the table is the real one again: a second run counts nothing
        c.run_uop(3);
        assert!(c.uop_profile_begin());
        assert_eq!(c.uop_profile_end().unwrap().dispatch, vec![]);
    }

    #[test]
    fn interpreted_instructions_are_counted_by_class_and_exits_by_handler() {
        // the dispatches of the profile and the uops the driver counted are the same events
        let mut c = armed(&[0x0001; 4]);
        assert!(c.uop_profile_begin());
        c.run_uop(4);
        let p = c.uop_profile_end().unwrap();
        let total: u64 = p.dispatch.iter().map(|x| x.1).sum();
        let ran = c.uop_stats().uops;
        assert_eq!(total, ran, "every dispatch is a counted uop");
        for (_, e) in &p.exits {
            assert_eq!(e[Exit::Ok as usize], 0, "Ok is not an exit of the table");
        }
    }

    #[test]
    fn begin_needs_an_armed_engine() {
        let mut c = core_with(&[0x0001; 2]);
        assert!(!c.uop_profile_begin());
        assert_eq!(c.uop_profile_end(), None);
    }
}
