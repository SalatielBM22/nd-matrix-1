//! Entry into a native block from the driver.
//!
//! OWNER: W4-NCORE. `drive/chain.rs` calls [`enter`] when `Block::native != NONE` and the block
//! is entered at its first uop (the one `#[cfg(feature = "uop-native")]` call of design 10.4).
//! The generated function (`block.rs`) runs the uops and returns an exit code; this function
//! gives it a [`NativeCtx`], and then does what `dispatch::run` does at an exit: materialize `pc`
//! and `steps` at the uop boundary (`exit::materialize`, the pc of each exit as in `exec/exit.rs`).
//!
//! A run that leaves no valid exit index poisons the table (one strike, spec 12.7) and panics;
//! a caller that survives the panic gets Tier 1 for every later entry.
//!
//! These cases use Tier 1 instead of (all of) the generated code, all exact:
//! * the table is poisoned: the dispatch loop runs every block;
//! * `room < block.steps` (the event deadline falls inside the block): the Tier 1 checked loop,
//!   which stops in front of the first uop that does not fit;
//! * the slot's identity (`pc`, `len`, `code_hash`) does not match the block, or the slot is
//!   empty: the dispatch loop runs the block;
//! * the handler returned [`DEOPT`](super::block::DEOPT): the rest of the block runs in the
//!   checked loop from the next uop, because a handler lowered the room.
use super::block::DEOPT;
use super::cache::{BlockInfo, Counters};
use super::ctx::NativeCtx;
use super::jit::fnv1a;
use crate::core::uop::exec::{self, exit};
use crate::core::uop::hot::UopHot;
use crate::core::uop::types::{Exit, Uop, UopCtx};
use crate::core::Core;

/// The signature of a generated block function.
type BlockFn = unsafe extern "C" fn(*mut NativeCtx, *const Uop) -> u32;

/// Runs block `id` natively with `room` steps before the event deadline. Returns the exit, the
/// index of the uop it happened at and the steps accounted, like `exec::run_block`.
pub(crate) fn enter(core: &mut Core, hot: &UopHot, id: u32, room: u32) -> (Exit, u32, u32) {
    let Some(table) = hot.native.as_deref() else {
        return tier1(core, hot, id, room, false);
    };
    if table.is_poisoned() {
        // one strike: a block of this engine once ran without a valid exit index (spec 12.7)
        Counters::add(&table.counters().declined, 1);
        return tier1(core, hot, id, room, false);
    }
    let Some(block) = hot.blocks.get(id as usize) else {
        return (Exit::Slow, 0, 0);
    };
    let (Some(entry), Some(info)) = (table.get(block.native), table.info(block.native)) else {
        return tier1(core, hot, id, room, false);
    };
    let uops = hot
        .arena
        .get(block.first as usize..(block.first + block.len) as usize);
    let Some(uops) = uops else {
        return (Exit::Slow, 0, 0);
    };
    if (info.pc, info.len, info.code_hash) != (block.pc, block.len, block.code_hash) {
        Counters::add(&table.counters().declined, 1);
        return tier1(core, hot, id, room, false);
    }
    if room < block.steps {
        Counters::add(&table.counters().declined, 1);
        return tier1(core, hot, id, room, true);
    }
    let cp: *mut Core = core;
    // SAFETY: `entry` is the address of a function this module emitted for exactly this block
    // (identity checked above) with the signature of `BlockFn`; `cp` is the one pointer to the
    // core during the call, derived from the `&mut Core` this function holds and not used again
    // until the call returns; `nc` outlives the call and `uops` is the slice of the block.
    let (code, nc) = unsafe {
        let mut nc = NativeCtx {
            ctx: UopCtx::new(cp, (*cp).steps, room),
            sram: (*cp).sram.as_mut_ptr(),
            fallbacks: 0,
        };
        let f: BlockFn = std::mem::transmute::<usize, BlockFn>(entry);
        let code = f(&mut nc, uops.as_ptr());
        (code, nc)
    };
    let (idx, done) = (nc.ctx.exit_idx, nc.ctx.done);
    let n = uops.len();
    // every exit of the generated code stores its index first; a code with no index (or one past
    // the block) means the function did not run as emitted, and the state of the core is unknown
    // (uops may have run), so there is no exact way on: stop loudly, with the evidence
    if (idx as usize) > n {
        table.poison();
        bad_exit(block.pc, info, entry, code, (idx, done, n));
    }
    let c = table.counters();
    if code == 0 {
        // the common exit: one add; the block's static totals are applied by `stats()`
        info.full_runs.set(info.full_runs.get() + 1);
        if nc.fallbacks != 0 {
            Counters::add(&c.fallbacks, nc.fallbacks);
        }
    } else {
        let attempted = idx + u32::from(code != DEOPT);
        let a = (attempted as usize).min(n);
        Counters::add(&c.entries, 1);
        Counters::add(&c.attempted, u64::from(attempted));
        Counters::add(&c.inline_gross, u64::from(info.inline_prefix[a]));
        Counters::add(&c.helper_calls, u64::from(info.helper_prefix[a]));
        Counters::add(&c.fallbacks, nc.fallbacks);
        Counters::add(&c.deopts, u64::from(code == DEOPT));
    }
    // SAFETY: `cp` is the live core again; `idx` is an index the generated code stored.
    unsafe {
        let ctx = &nc.ctx;
        let at = |i: u32| uops.get(i as usize).map_or(block.end_pc, |u| u.pc);
        match code {
            0 => {
                exit::materialize(&mut *cp, ctx, block.end_pc);
                (Exit::Ok, n as u32, done)
            }
            1 => {
                exit::materialize(&mut *cp, ctx, ctx.next_pc);
                (Exit::Jump, idx, done)
            }
            4 => {
                exit::materialize(
                    &mut *cp,
                    ctx,
                    exit::resume_pc(uops, idx as usize, block.end_pc),
                );
                (Exit::Smc, idx, done)
            }
            DEOPT => {
                exit::materialize(&mut *cp, ctx, at(idx));
                let rest = ctx.room.saturating_sub(done);
                let (e, i, more) = exec::run_block_checked(&mut *cp, hot, id, idx, rest);
                (e, i, done + more)
            }
            c => {
                // Fault, Guard, Slow: the uop did not run, the pc is its own
                exit::materialize(&mut *cp, ctx, at(idx));
                (Exit::from_u32(c).unwrap_or(Exit::Slow), idx, done)
            }
        }
    }
}

/// Reports a run that left no valid exit index and panics. Compares the machine code now in
/// memory with the bytes Cranelift emitted: equal means the memory is right and the processor
/// ran something else (a stale instruction stream), different means the memory was overwritten.
#[cold]
#[inline(never)]
fn bad_exit(pc: u32, info: &BlockInfo, entry: usize, code: u32, at: (u32, u32, usize)) -> ! {
    let (idx, done, n) = at;
    let (len, want) = info.image;
    // SAFETY: `entry` is the finalized function of `len` bytes owned by the live module.
    let got = unsafe { std::slice::from_raw_parts(entry as *const u8, len as usize) };
    let same = fnv1a(got) == want;
    panic!(
        "native block pc {pc:#x} returned code {code} with exit index {idx:#x} (block of {n} \
         uops, done {done}); entry {entry:#x}, image {len} bytes, memory {} the emitted code, \
         thread {:?}",
        if same { "equals" } else { "DIFFERS from" },
        std::thread::current().id()
    );
}

/// Runs the block in Tier 1: the checked loop when `checked`, else the dispatch loop.
fn tier1(core: &mut Core, hot: &UopHot, id: u32, room: u32, checked: bool) -> (Exit, u32, u32) {
    // SAFETY: as `exec::run_block`: `hot` is the table the block was built for.
    unsafe {
        if checked {
            exec::run_block_checked(core, hot, id, 0, room)
        } else {
            exec::run_block(core, hot, id, 0, room)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_id_that_does_not_exist_asks_for_the_interpreter_and_changes_nothing() {
        let mut c = core_with(&[0x0001]);
        let (pc, steps) = (c.pc, c.steps);
        let hot = UopHot::new();
        assert_eq!(enter(&mut c, &hot, 0, 8), (Exit::Slow, 0, 0));
        assert_eq!((c.pc, c.steps), (pc, steps));
    }

    /// The panic message of a run without an exit index.
    fn bad_exit_message(image: &[u8], recorded: &[u8]) -> String {
        let info = BlockInfo {
            pc: 0x12_0000,
            len: 1,
            code_hash: 0,
            inline_prefix: vec![0, 0].into(),
            helper_prefix: vec![0, 0].into(),
            full_runs: Default::default(),
            image: (recorded.len() as u32, fnv1a(recorded)),
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            bad_exit(
                0x12_0000,
                &info,
                image.as_ptr() as usize,
                3,
                (u32::MAX, 0, 1),
            )
        }));
        let e = r.expect_err("a run without an index must stop");
        e.downcast_ref::<String>()
            .cloned()
            .expect("a formatted message")
    }

    #[test]
    fn a_run_without_an_exit_index_stops_and_says_whether_the_code_memory_is_intact() {
        let code = [0xd5, 0x03, 0x20, 0x1f, 0xc0, 0x03, 0x5f, 0xd6];
        let same = bad_exit_message(&code, &code);
        assert!(
            same.contains("pc 0x120000") && same.contains("code 3"),
            "{same}"
        );
        assert!(
            same.contains("0xffffffff") && same.contains("equals the emitted"),
            "{same}"
        );
        let mut hit = code;
        hit[0] ^= 1;
        let diff = bad_exit_message(&hit, &code);
        assert!(diff.contains("DIFFERS from the emitted"), "{diff}");
    }

    use crate::core::support::{core_with, CODE};
    use crate::core::uop::lower::builder::BlockBuilder;
    use crate::core::uop::native::cache::NativeTable;
    use crate::core::uop::types::{GuardClass, UopKind};
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// A "block function" that returns `Fault` and never stores an exit index.
    unsafe extern "C" fn leaves_the_index_unset(_: *mut NativeCtx, _: *const Uop) -> u32 {
        3
    }

    /// A "block function" that stores an exit index far past the block.
    unsafe extern "C" fn stores_an_index_past_the_block(nc: *mut NativeCtx, _: *const Uop) -> u32 {
        (*nc).ctx.exit_idx = 99;
        3
    }

    /// A block of three NOPs whose slot holds `stub` instead of generated code.
    fn rig(stub: usize) -> (UopHot, Core) {
        let mut hot = UopHot::new();
        let mut b = BlockBuilder::new(CODE, false, false);
        for k in 0..3 {
            b.push(Uop::new(UopKind::NOP, 1, CODE + k, 0, 0));
            b.set_end(CODE + k + 1);
        }
        let (block, uops) = b.finish(GuardClass::Plain);
        let info = BlockInfo {
            pc: block.pc,
            len: block.len,
            code_hash: block.code_hash,
            inline_prefix: vec![0; 4].into(),
            helper_prefix: vec![0; 4].into(),
            full_runs: Default::default(),
            image: (0, 0),
        };
        hot.install(vec![block], uops);
        let mut table = NativeTable::new();
        hot.blocks[0].native = table.install_block(stub, info).expect("slot");
        hot.native = Some(Box::new(table));
        let mut c = core_with(&[0x0001; 5]);
        c.steps = 1000;
        c.irq.due = u64::MAX;
        (hot, c)
    }

    fn panic_text(r: std::thread::Result<(Exit, u32, u32)>) -> String {
        let e = r.expect_err("a run without a valid exit index must panic");
        e.downcast_ref::<String>()
            .cloned()
            .expect("a formatted message")
    }

    /// Fails with the guard `if (idx as usize) > n` mutated to `if false && ...`: the run then
    /// returns a result built from a missing index instead of stopping.
    #[test]
    fn a_function_that_leaves_the_exit_index_unset_stops_enter() {
        let (hot, mut c) = rig(leaves_the_index_unset as BlockFn as usize);
        let msg = panic_text(catch_unwind(AssertUnwindSafe(|| {
            enter(&mut c, &hot, 0, 100)
        })));
        assert!(
            msg.contains("returned code 3 with exit index 0xffffffff"),
            "{msg}"
        );
        assert!(msg.contains("block of 3 uops"), "{msg}");
    }

    #[test]
    fn an_exit_index_past_the_block_stops_enter() {
        let (hot, mut c) = rig(stores_an_index_past_the_block as BlockFn as usize);
        let msg = panic_text(catch_unwind(AssertUnwindSafe(|| {
            enter(&mut c, &hot, 0, 100)
        })));
        assert!(msg.contains("exit index 0x63"), "{msg}");
    }

    #[test]
    fn after_one_bad_exit_every_entry_runs_tier_1_and_equals_the_dispatch_loop() {
        let (hot, mut c) = rig(leaves_the_index_unset as BlockFn as usize);
        let table = hot.native.as_deref().expect("table");
        assert!(!table.is_poisoned());
        let _ = catch_unwind(AssertUnwindSafe(|| enter(&mut c, &hot, 0, 100)));
        assert!(table.is_poisoned());
        // the stub is never called again: the block runs in the dispatch loop
        let (mut a, mut b) = (core_with(&[0x0001; 5]), core_with(&[0x0001; 5]));
        (a.steps, b.steps) = (1000, 1000);
        (a.irq.due, b.irq.due) = (u64::MAX, u64::MAX);
        let native = enter(&mut a, &hot, 0, 100);
        // SAFETY: `hot` is the table of the block, no other reference to `b` is alive.
        let tier1 = unsafe { exec::run_block(&mut b, &hot, 0, 0, 100) };
        assert_eq!((native, a.pc, a.steps), (tier1, b.pc, b.steps));
        assert_eq!(native, (Exit::Ok, 3, 3));
        assert_eq!(table.stats().declined, 1);
    }
}
