//! The exit protocol of a native block against the dispatch loop, on blocks of probe handlers.
//!
//! OWNER: W4-NCORE (test build only). The probe handler answers the exit code its `b` operand
//! names (the same probe `exec/dispatch.rs` tests use), so every exit of the protocol, the room
//! lowered mid-block (the deopt), `UF_FIN` and `UF_CB` tails and a mid-block budget expiry can be
//! placed at any uop of a block, and `enter` must equal `exec::run_block` in the result, the core
//! and the sequence of uops that ran. Handler ABI of the real families is not in play here; the
//! family tests (`diff_fixed`, `diff_move`, `diff_flow`) cover those on the interpreter.
use super::install::NativeReport;
use super::mutant::{self, NMutant};
use super::{enter, FAM_FLOW};
use crate::core::support::{core_with, CODE};
use crate::core::uop::config::UopConfig;
use crate::core::uop::exec;
use crate::core::uop::hot::UopHot;
use crate::core::uop::lower::builder::BlockBuilder;
use crate::core::uop::types::{Exit, GuardClass, Uop, UopCtx, UopKind, UF_CB, UF_FIN};
use crate::core::Core;

thread_local! {
    /// Uops the probe ran, by `u.a`.
    static RAN: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Probe: records `u.a`; `b` 1 writes a jump target, 9 pokes `irq.due` without lowering the room,
/// 10 lowers the room to 0, 11 pokes `irq.due` to 0 and lowers the room by `due_room`; other
/// values answer that exit code.
unsafe extern "C" fn probe(ctx: *mut UopCtx, u: *const Uop) -> u32 {
    let (ctx, u) = (&mut *ctx, &*u);
    RAN.with(|r| r.borrow_mut().push(u.a));
    match u.b {
        1 => ctx.next_pc = 0x12_0777,
        9 => (*ctx.core).irq.due = 0,
        10 => ctx.room = 0,
        _ => {}
    }
    if matches!(u.b, 9 | 10) {
        return Exit::Ok as u32;
    }
    u.b.min(5)
}

const KIND: UopKind = UopKind(UopKind::MOVE_BASE + 1);

/// A block of `n` one-step uops; uop `k` has `b = exits[k]` and `flags[k]`. Native code installed.
fn rig(n: u32, exits: &[(u32, u32)], flags: &[(u32, u8)]) -> (UopHot, NativeReport) {
    let mut hot = UopHot::new();
    hot.handlers[usize::from(KIND.0)] = probe;
    let mut b = BlockBuilder::new(CODE, false, false);
    for k in 0..n {
        let arg = exits.iter().find(|(i, _)| *i == k).map_or(0, |e| e.1);
        let mut u = Uop::new(KIND, 1, CODE + k, k, arg);
        u.flags = flags.iter().find(|(i, _)| *i == k).map_or(0, |f| f.1);
        b.push(u);
        b.set_end(CODE + k + 1);
    }
    let (block, uops) = b.finish(GuardClass::Plain);
    hot.install(vec![block], uops);
    let mut c = core_with(&vec![0x0001; n as usize + 2]);
    c.uop = Some(Box::new(hot));
    c.uop_run.cfg = UopConfig {
        native: true,
        families: FAM_FLOW,
        ..UopConfig::default()
    };
    c.uop_run.active = true;
    let rep = c.uop_native_install();
    (*c.uop.take().expect("hot"), rep)
}

fn fresh(n: u32) -> Core {
    let mut c = core_with(&vec![0x0001; n as usize + 2]);
    c.steps = 1000;
    c.irq.due = u64::MAX;
    c
}

fn ran() -> Vec<u32> {
    RAN.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Runs the block both ways and returns the first difference as text.
fn compare(
    n: u32,
    exits: &[(u32, u32)],
    flags: &[(u32, u8)],
    room: u32,
    loops: bool,
) -> Option<String> {
    let (hot, rep) = rig(n, exits, flags);
    assert_eq!(rep.installed, 1, "the block was not compiled: {rep:?}");
    compare_on(&hot, n, flags, room, loops)
}

/// [`compare`] on a block already built.
fn compare_on(hot: &UopHot, n: u32, flags: &[(u32, u8)], room: u32, loops: bool) -> Option<String> {
    let setup = |c: &mut Core| {
        if loops {
            c.loops.push(crate::core::types::LoopFrame {
                start: CODE,
                end: CODE + 1,
                remaining: 2,
                ..Default::default()
            });
        }
        c.cb_wrap
            .set(u8::from(flags.iter().any(|f| f.1 & UF_CB != 0)));
    };
    let (mut t1, mut nat) = (fresh(n), fresh(n));
    setup(&mut t1);
    setup(&mut nat);
    ran();
    // SAFETY: `hot` is the table of the blocks, no other reference to either core is alive.
    let a = unsafe { exec::run_block(&mut t1, hot, 0, 0, room) };
    let seq_a = ran();
    let b = enter(&mut nat, hot, 0, room);
    let seq_b = ran();
    if a != b {
        return Some(format!("result: dispatch {a:?} native {b:?}"));
    }
    if seq_a != seq_b {
        return Some(format!("uops run: dispatch {seq_a:?} native {seq_b:?}"));
    }
    if (t1.pc, t1.steps, t1.irq.due, t1.loops.len())
        != (nat.pc, nat.steps, nat.irq.due, nat.loops.len())
    {
        return Some(format!(
            "core: dispatch {:?} native {:?}",
            (t1.pc, t1.steps, t1.irq.due, t1.loops.len()),
            (nat.pc, nat.steps, nat.irq.due, nat.loops.len())
        ));
    }
    None
}

/// Every placement of one non-`Ok` event over blocks of 1 to 5 uops and rooms around the block.
fn sweep(m: Option<NMutant>) -> (u32, Vec<String>) {
    let run = || {
        let (mut cases, mut found) = (0, Vec::new());
        'sweep: for n in 1..=5u32 {
            for at in 0..n {
                for code in [0u32, 1, 2, 3, 4, 5, 9, 10, 7] {
                    for flags in [
                        vec![],
                        vec![(at, UF_FIN)],
                        vec![(at, UF_CB)],
                        vec![(0, UF_FIN | UF_CB)],
                    ] {
                        let (hot, rep) = rig(n, &[(at, code)], &flags);
                        assert_eq!(rep.installed, 1, "the block was not compiled: {rep:?}");
                        for room in [0, 1, n.saturating_sub(1), n, n + 3] {
                            for loops in [false, true] {
                                cases += 1;
                                if let Some(d) = compare_on(&hot, n, &flags, room, loops) {
                                    let stop = m.is_some();
                                    found.push(format!("n {n} at {at} code {code} room {room} flags {flags:?} loops {loops}: {d}"));
                                    if stop {
                                        break 'sweep;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        (cases, found)
    };
    match m {
        Some(m) => mutant::with(m, run),
        None => run(),
    }
}

#[test]
fn every_exit_placement_equals_the_dispatch_loop() {
    let (cases, found) = sweep(None);
    assert!(cases > 4000, "{cases}");
    assert!(
        found.is_empty(),
        "{} differences, first: {}",
        found.len(),
        found[0]
    );
}

#[test]
fn a_handler_that_lowers_the_room_hands_the_rest_of_the_block_to_the_checked_loop() {
    // uop 1 sets the room to 0: uop 2 must not run, and the block exits Slow in front of it
    let (hot, rep) = rig(4, &[(1, 10)], &[]);
    assert_eq!(rep.installed, 1);
    let mut c = fresh(4);
    ran();
    let r = enter(&mut c, &hot, 0, 100);
    assert_eq!(r, (Exit::Slow, 2, 2));
    assert_eq!((c.pc, c.steps, ran()), (CODE + 2, 1002, vec![0, 1]));
    let st = hot.native.as_deref().expect("table").stats();
    assert_eq!((st.entries, st.deopts, st.attempted), (1, 1, 2));
}

#[test]
fn a_budget_that_ends_inside_the_block_runs_the_checked_loop_and_counts_a_decline() {
    let (hot, _) = rig(4, &[], &[]);
    let mut c = fresh(4);
    ran();
    assert_eq!(enter(&mut c, &hot, 0, 2), (Exit::Slow, 2, 2));
    assert_eq!(ran(), vec![0, 1]);
    let st = hot.native.as_deref().unwrap().stats();
    assert_eq!((st.entries, st.declined), (0, 1));
}

#[test]
fn a_block_whose_identity_changed_runs_in_tier_1() {
    let (mut hot, _) = rig(3, &[], &[]);
    hot.blocks[0].code_hash ^= 1;
    let mut c = fresh(3);
    ran();
    assert_eq!(enter(&mut c, &hot, 0, 50), (Exit::Ok, 3, 3));
    assert_eq!(ran(), vec![0, 1, 2]);
    assert_eq!(hot.native.as_deref().unwrap().stats().declined, 1);
}

#[test]
fn the_planted_faults_of_the_protocol_are_seen_by_the_sweep() {
    for m in [NMutant::DoneOffByOne, NMutant::SkipRoomCheck] {
        let (_, found) = sweep(Some(m));
        assert!(!found.is_empty(), "{m:?} went unnoticed by the exit sweep");
    }
}
