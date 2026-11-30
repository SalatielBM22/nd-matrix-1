//! Rust functions generated code calls where the state is not a scalar at a known offset.
//!
//! OWNER: W4-NCORE. Two of them, both `extern "C"` with scalar arguments:
//!
//! * [`native_after`] is the `after()` of `exec/dispatch.rs` (the tail the dispatch loop runs
//!   after a uop with `UF_FIN` or `UF_CB`): `finish_step`, the wrap latch and the room update, in
//!   that order. The kind and the next pc of the instruction are known when the block is emitted
//!   (code that changes drops the block), so the decode-cache lookup of `h_core::finish_at` is
//!   replaced by two constants. `finish_step` only looks at whether the kind is `T12a`
//!   (`branch.rs`, `h_flow/mod.rs::NOT_DO`), which is all `t12a` carries.
//! * [`native_quiet`] answers "no loop frame and no delayed branch pending", the test of
//!   `h_flow::end_step` before a branch may skip `finish_step`. `Vec` and `Option` have no
//!   guaranteed layout, so generated code does not read them.
use crate::core::uop::exec::event;
use crate::core::uop::types::{Uop, UopCtx, UF_CB, UF_FIN};
use crate::core::Core;
use crate::visa::Kind;

/// The tail of a uop with `UF_FIN` or `UF_CB`; returns 1 when `finish_step` moved the pc away
/// from `next` (the target is then in `ctx.next_pc`), else 0.
///
/// # Safety
/// `ctx` is the live context of the running block (`ctx.core` its core) and `u` a uop of that
/// block; nothing else touches the core during the call.
pub unsafe extern "C" fn native_after(
    ctx: *mut UopCtx,
    u: *const Uop,
    next: u32,
    t12a: u32,
) -> u32 {
    let (ctx, u) = (&mut *ctx, &*u);
    let core = &mut *ctx.core;
    let mut jumped = false;
    if u.flags & UF_FIN != 0 {
        let kind = if t12a != 0 { Kind::T12a } else { Kind::T8a };
        let to = core.finish_step(u.pc, kind, next);
        if to != next {
            ctx.next_pc = to;
            jumped = true;
        }
    }
    if u.flags & UF_CB != 0 && core.cb_wrap.get() != 0 {
        core.latch_cb_overflow();
    }
    ctx.room = ctx.room.min(event::due_room(core, ctx.base_steps));
    u32::from(jumped)
}

/// 1 when the core has no loop frame and no delayed branch pending, else 0.
///
/// # Safety
/// `core` points to a live core.
pub unsafe extern "C" fn native_quiet(core: *const Core) -> u32 {
    let core = &*core;
    u32::from(core.loops.is_empty() && core.pending.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::{core_with, CODE};
    use crate::core::types::{LoopFrame, Pending};
    use crate::core::uop::exec::h_core::finish_at;
    use crate::core::uop::types::UopKind;

    fn ctx_for(c: &mut Core) -> UopCtx {
        let steps = c.steps;
        UopCtx::new(c as *mut Core, steps, 100)
    }

    #[test]
    fn quiet_is_false_with_a_loop_frame_or_a_pending_branch() {
        let mut c = core_with(&[0x0001; 4]);
        assert_eq!(unsafe { native_quiet(&c) }, 1);
        c.loops.push(LoopFrame::default());
        assert_eq!(unsafe { native_quiet(&c) }, 0);
        c.loops.clear();
        c.pending = Some(Pending {
            slots: 2,
            target: CODE,
            call: false,
        });
        assert_eq!(unsafe { native_quiet(&c) }, 0);
    }

    /// The loop back-edge: the helper with the constants of the instruction equals `finish_at`
    /// (the decode-cache form the dispatch loop uses), on the core and on the answer.
    #[test]
    fn after_equals_finish_at_on_a_loop_end() {
        let frame = LoopFrame {
            start: CODE,
            end: CODE + 1,
            remaining: 3,
            ..Default::default()
        };
        let (mut a, mut b) = (core_with(&[0x0001; 4]), core_with(&[0x0001; 4]));
        a.loops.push(frame);
        b.loops.push(frame);
        let (next, to) = finish_at(&mut a, CODE + 1);
        let mut u = Uop::new(UopKind::NOP, 1, CODE + 1, 0, 0);
        u.flags = UF_FIN;
        let mut ctx = ctx_for(&mut b);
        let jumped = unsafe { native_after(&mut ctx, &u, next, 0) };
        assert_eq!((jumped, ctx.next_pc), (1, to));
        assert_eq!(to, CODE, "back to the loop start");
        assert_eq!(a.loops[0].remaining, b.loops[0].remaining);
        assert_eq!(b.loops[0].remaining, 2);
    }

    #[test]
    fn after_without_a_jump_returns_zero_and_lowers_the_room_to_the_deadline() {
        let mut c = core_with(&[0x0001; 4]);
        c.irq.due = c.steps + 7;
        let mut u = Uop::new(UopKind::NOP, 1, CODE, 0, 0);
        u.flags = UF_FIN;
        let mut ctx = ctx_for(&mut c);
        assert_eq!(unsafe { native_after(&mut ctx, &u, CODE + 1, 0) }, 0);
        assert_eq!(ctx.room, 7, "min(100, due - base)");
        assert_eq!(ctx.next_pc, u32::MAX);
    }

    #[test]
    fn the_wrap_latch_runs_for_a_cb_uop_and_pokes_the_deadline() {
        let mut c = core_with(&[0x0001; 4]);
        c.cb_wrap.set(1);
        let mut u = Uop::new(UopKind::NOP, 1, CODE, 0, 0);
        u.flags = UF_CB;
        let mut ctx = ctx_for(&mut c);
        assert_eq!(unsafe { native_after(&mut ctx, &u, CODE + 1, 0) }, 0);
        assert_eq!((c.cb_wrap.get(), c.irq.due, ctx.room), (0, 0, 0));
    }
}
