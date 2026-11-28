//! The census of the fuzz: which uop kinds ran, counted per kind, so that a green sweep proves the
//! handlers it is green for were executed.
//!
//! OWNER: W3-FUZZ. `DiffRun::exercised` says that some fast uop ran; it cannot say that every kind
//! did, and a family whose generator never produces one of its kinds passes every differential test
//! vacuously for that kind. [`install`] wraps every registered handler of an engine core with a
//! counter (the wrapper calls the real handler and counts a uop that ran: `Ok`, `Jump` or `Smc`,
//! the exits after which the uop's effect is done; a `Slow`, `Fault` or `Guard` exit is counted
//! apart as a bail), [`take`] returns the counts of the run. The counters live in thread-locals,
//! like the wrappers of `verify::mutate`: a handler is a bare `extern "C"` pointer and captures
//! nothing, and a test runs on one thread.
//!
//! The wrapper is the outermost one: install it after `scenario::plant`, so the count also covers a
//! planted wrong handler. [`unexercised`] is the verdict on a set of counts; the test of the whole
//! fuzz (`the_fuzz_runs_every_registered_kind`) draws one of each shape and applies it.
use crate::core::uop::exec::{h_core, h_fixed, h_float, h_flow, h_move};
use crate::core::uop::types::{bail_handler, Exit, Handler, KindFamily, Uop, UopCtx, UopKind};
use crate::core::Core;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// What one run did per kind: uops that ran, and uops that answered with a bail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Count {
    pub ran: u64,
    pub bailed: u64,
}

thread_local! {
    /// The handlers [`install`] wrapped, by kind.
    static INNER: RefCell<Vec<Handler>> = const { RefCell::new(Vec::new()) };
    /// Counts since the last [`install`] or [`take`], by kind.
    static COUNTS: RefCell<BTreeMap<u16, Count>> = const { RefCell::new(BTreeMap::new()) };
}

/// The wrapper: runs the real handler of `u.h` and counts the outcome.
unsafe extern "C" fn counting(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    let kind = (*u).h;
    let inner = INNER.with(|t| t.borrow().get(usize::from(kind)).copied());
    let exit = match inner {
        Some(h) => h(ctx, u),
        None => Exit::Slow as u32,
    };
    let ran = matches!(
        Exit::from_u32(exit),
        Some(Exit::Ok | Exit::Jump | Exit::Smc)
    );
    COUNTS.with(|c| {
        let mut counts = c.borrow_mut();
        let n = counts.entry(kind).or_default();
        if ran {
            n.ran += 1;
        } else {
            n.bailed += 1;
        }
    });
    exit
}

/// Wraps every registered handler of the engine core `core` and clears the counts. No-op on a core
/// without an engine.
pub(super) fn install(core: &mut Core) {
    let Some(hot) = core.uop.as_mut() else {
        return;
    };
    INNER.with(|t| *t.borrow_mut() = hot.handlers.to_vec());
    COUNTS.with(|c| c.borrow_mut().clear());
    for k in registered() {
        hot.handlers[usize::from(k)] = counting;
    }
}

/// The counts since [`install`], in kind order, and resets them.
pub(super) fn take() -> Vec<(u16, Count)> {
    COUNTS.with(|c| std::mem::take(&mut *c.borrow_mut()).into_iter().collect())
}

/// A handler that no family registered: the filler of a table in which the families register
/// themselves (see [`registered`]).
unsafe extern "C" fn unregistered(_ctx: *mut UopCtx, _u: *const Uop) -> u32 {
    Exit::Slow as u32
}

/// Every kind the engine registers a handler for, in table order: the families register into a
/// table filled with one sentinel, and a slot that no longer holds that very pointer is a kind.
/// (A pointer to `bail_handler` taken in another place is not a safe sentinel: on macOS a second
/// cast of the same function gave another address, which made every slot look registered.)
pub(super) fn registered() -> Vec<u16> {
    let sentinel: Handler = unregistered;
    let mut t = vec![sentinel; usize::from(UopKind::MAX)];
    h_core::register(&mut t);
    h_float::register(&mut t);
    h_fixed::register(&mut t);
    h_move::register(&mut t);
    h_flow::register(&mut t);
    let bail_slot = usize::from(UopKind::BAIL.0);
    t.iter()
        .enumerate()
        .filter(|(k, h)| *k != bail_slot && **h as usize != sentinel as usize)
        .map(|(k, _)| k as u16)
        .collect()
}

/// A name for messages: the family and the index.
pub(super) fn name(kind: u16) -> String {
    let fam = UopKind(kind)
        .family()
        .map_or("?".into(), |f| format!("{f:?}"));
    format!("{fam}:{kind:#05x}")
}

/// The kinds of `registered` that did not run in `ran` (a kind that only bailed did not run) and
/// are not in `excused`, as names.
pub(super) fn unexercised(
    registered: &[u16],
    ran: &BTreeMap<u16, Count>,
    excused: &[u16],
) -> Vec<String> {
    registered
        .iter()
        .filter(|k| ran.get(k).is_none_or(|c| c.ran == 0) && !excused.contains(k))
        .map(|k| name(*k))
        .collect()
}

/// The families that have a registered kind (every one but `Core` must).
pub(super) fn families(registered: &[u16]) -> Vec<KindFamily> {
    KindFamily::ALL
        .into_iter()
        .filter(|f| registered.iter().any(|k| UopKind(*k).family() == Some(*f)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::config::UopConfig;
    use crate::core::uop::verify::gen::{core_with_code, CODE_PC};

    /// `R3 = R1 + R2` (float add).
    const FADD: [u16; 3] = [0x013e, 0x0000, 0x1312];

    #[test]
    fn every_family_registers_kinds_and_the_bail_slot_is_not_one() {
        let r = registered();
        assert_eq!(families(&r), KindFamily::ALL.to_vec());
        assert!(
            !r.contains(&UopKind::BAIL.0) && r.len() > 20,
            "{} kinds",
            r.len()
        );
    }

    #[test]
    fn the_wrapper_counts_the_uops_that_ran_and_leaves_the_result_alone() {
        let code = FADD.repeat(4);
        let (mut want, mut got) = (core_with_code(&code), core_with_code(&code));
        got.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 12)])
            .unwrap();
        install(&mut got);
        want.run(4);
        got.run_uop(4);
        assert_eq!(
            crate::core::uop::verify::compare::exact_diff(&want, &got),
            None
        );
        let counts = take();
        let ran: u64 = counts.iter().map(|(_, c)| c.ran).sum();
        // the engine's own counter of dispatched uops: fused instructions make fewer uops than steps
        assert_eq!(ran, got.uop_stats().uops, "{counts:?}");
        assert!(
            counts.iter().all(|(k, _)| *k > UopKind::BAIL.0),
            "{counts:?}"
        );
        assert!(take().is_empty(), "taking resets the counts");
    }

    #[test]
    fn a_handler_that_bails_is_counted_apart_and_is_not_an_execution() {
        // the bail handler is not wrapped (it is no kind), so use the real one: a float add that
        // raises an exception on every operand pair answers `Slow` and runs through the interpreter
        let mut got = core_with_code(&FADD.repeat(2));
        got.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 6)])
            .unwrap();
        install(&mut got);
        INNER.with(|t| {
            t.borrow_mut()
                .iter_mut()
                .for_each(|h| *h = bail_handler as Handler)
        });
        got.run_uop(2);
        let counts = take();
        assert!(
            counts.iter().all(|(_, c)| c.ran == 0 && c.bailed > 0),
            "{counts:?}"
        );
        let ran: BTreeMap<_, _> = counts.into_iter().collect();
        let all: Vec<u16> = ran.keys().copied().collect();
        assert_eq!(
            unexercised(&all, &ran, &[]).len(),
            all.len(),
            "a bail is not a run"
        );
    }

    #[test]
    fn the_verdict_names_a_kind_that_did_not_run_and_honours_the_excuse() {
        let ran: BTreeMap<u16, Count> = [(0x100, Count { ran: 3, bailed: 0 })].into();
        let reg = [0x100, 0x101, 0x300];
        assert_eq!(unexercised(&reg, &ran, &[]), [name(0x101), name(0x300)]);
        assert_eq!(unexercised(&reg, &ran, &[0x300]), [name(0x101)]);
        assert!(unexercised(&reg[..1], &ran, &[]).is_empty());
        assert_eq!(name(0x300), "Move:0x300");
    }
}
