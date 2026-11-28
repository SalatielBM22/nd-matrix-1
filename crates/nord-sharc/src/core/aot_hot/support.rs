//! Test fixtures shared by the `aot_hot` submodules.
use super::{AotBlock, Core, Fault};
use crate::core::support::core_with;

/// Test block: runs `steps` plain NOP steps through the interpreter, like an all-interpreter
/// item block would.
pub(super) fn nop_block(start: u32, steps: u32) -> AotBlock {
    fn run2(core: &mut Core) -> Result<(), Fault> {
        core.step()?;
        core.step()
    }
    AotBlock {
        start,
        last: start + steps - 1,
        steps,
        native: 0,
        dynamic: false,
        code: &[1, 0, 1, 0],
        ev: false,
        run: run2,
    }
}

pub(super) fn simd_core() -> Core {
    let mut c = core_with(&[0x0001u16, 0x0001, 0x0001]);
    c.mode1 |= 1 << 21;
    c.irq.due = u64::MAX;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixtures_run_their_steps_in_simd_mode_with_no_event_due() {
        let mut c = simd_core();
        let b = nop_block(c.pc, 2);
        assert_eq!(
            (b.start, b.last, b.steps, b.dynamic),
            (c.pc, c.pc + 1, 2, false)
        );
        assert_eq!((b.run)(&mut c), Ok(()));
        assert_eq!(c.steps, 2);
        assert!(c.mode1 & (1 << 21) != 0 && c.irq.due == u64::MAX);
    }
}
