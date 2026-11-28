//! OWNER: W3-NINT. Tests of `backend.rs`: the compile and run protocol of `NativeBackend` on
//! real traces, and the checks the mutation suite of `difftest.rs` reuses.

use super::backend::*;
use crate::machine::sb::backend::{Backend, EXIT_SLOW, EXIT_STEPPED};
use crate::machine::sb::uop::Sb;

/// A machine holding `words` at `0xC000_0000` and the trace the builder makes there.
pub(crate) fn trace_of(words: &[u32]) -> (crate::machine::Machine, Sb) {
    use crate::machine::sb::trace::{build, BuildOpts};
    let mut m = crate::machine::Machine::new();
    for (i, w) in words.iter().enumerate() {
        m.bus.mem.write32(0xC000_0000 + 4 * i as u32, *w);
    }
    m.cpu.r[15] = 0xC000_0000;
    let sb = build(&mut m.bus.mem, 0xC000_0000, &BuildOpts::default()).unwrap();
    (m, sb)
}

/// A run while `bus.probing` is set executes nothing and answers `EXIT_SLOW` (killed by
/// mutant 899, which lets the code run). `Err` names the difference.
pub(crate) fn probing_check() -> Result<(), String> {
    let Some(mut be) = NativeBackend::for_evidence() else {
        return Ok(());
    };
    let (mut m, sb) = trace_of(&[0xE3A0_0001, 0xE12F_FF1E]);
    let id = be.compile(&sb).ok_or("the trace was not compiled")?;
    m.bus.probing = true;
    let mut left = 5;
    let out = be.run(id, &mut m.cpu, &mut m.bus, &mut left);
    let seen = (out.exit, left, m.cpu.insns, m.cpu.r[0]);
    if seen == (EXIT_SLOW, 5, 0, 0) {
        Ok(())
    } else {
        Err(format!("a run while probing: {seen:?}"))
    }
}

mod tests {
    use super::*;
    use crate::machine::sb::cache::tiny_trace;

    fn evidence() -> Option<NativeBackend> {
        let b = NativeBackend::for_evidence();
        if b.is_none() {
            println!("skipped: this host cannot run native code (the fallback is asserted)");
            super::super::emit::testing::assert_fallback();
        }
        b
    }

    #[test]
    fn a_compiled_trace_runs_applies_its_exit_and_is_released() {
        let Some(mut be) = evidence() else { return };
        assert_eq!(be.name(), "native");
        // mov r0,#42 ; add r0,r0,#1 ; bx lr
        let (mut m, sb) = trace_of(&[0xE3A0_002A, 0xE280_0001, 0xE12F_FF1E]);
        m.cpu.r[14] = 0xC000_0100;
        let id = be.compile(&sb).expect("a data-processing trace is native");
        assert_eq!(be.live(), 1);
        let mut left = 10;
        let out = be.run(id, &mut m.cpu, &mut m.bus, &mut left);
        assert_eq!((m.cpu.r[0], m.cpu.r[15], m.cpu.insns), (43, 0xC000_0100, 3));
        assert_eq!((left, m.bus.pc, out.target), (7, 0xC000_0008, 0xC000_0100));
        assert!(usize::from(out.exit) < sb.exits.len());
        be.release(id);
        be.release(id);
        assert_eq!(be.live(), 0, "a second release is a no-op");
    }

    #[test]
    fn a_trace_that_leaves_for_the_interpreter_is_stepped_once_and_reports_it() {
        let Some(mut be) = evidence() else { return };
        // mov r0,#5 ; swp r1,r2,[r3] (the interpreter's: never native) ; mov r0,#9 ; bx lr
        let (mut m, sb) = trace_of(&[0xE3A0_0005, 0xE103_1092, 0xE3A0_0009, 0xE12F_FF1E]);
        m.cpu.r[3] = 0x4000;
        m.cpu.r[2] = 7;
        let id = be.compile(&sb).expect("one instruction runs natively");
        let mut left = 10;
        let out = be.run(id, &mut m.cpu, &mut m.bus, &mut left);
        assert_eq!(out.exit, EXIT_STEPPED);
        assert_eq!((m.cpu.insns, left), (2, 8), "one native, one stepped");
        assert_eq!(
            (m.cpu.r[0], m.cpu.r[15], out.target),
            (5, 0xC000_0008, 0xC000_0008)
        );
        assert_eq!((m.cpu.r[1], m.bus.mem.read32(0x4000)), (0, 7), "swp ran");
    }

    #[test]
    fn a_trace_whose_first_uop_stays_on_the_interpreter_is_not_compiled() {
        let Some(mut be) = evidence() else { return };
        let (_, sb) = trace_of(&[0xE103_1092, 0xE12F_FF1E]);
        assert_eq!(be.compile(&sb), None);
        assert_eq!((be.live(), be.code_bytes()), (0, 0));
    }

    #[test]
    fn probing_runs_nothing_and_a_released_module_starts_over() {
        let Some(mut be) = evidence() else { return };
        probing_check().unwrap();
        let (_, sb) = trace_of(&[0xE3A0_0001, 0xE12F_FF1E]);
        let id = be.compile(&sb).unwrap();
        be.release(id);
        let bytes = be.code_bytes();
        assert!(bytes > 0, "released code stays until the module is reset");
        let again = be.compile(&sb).unwrap();
        assert_eq!(again, 0, "ids start over with the module");
        assert_eq!(be.code_bytes(), bytes, "the module was reset, not grown");
    }

    #[test]
    fn a_full_module_leaves_new_traces_on_tier_2_and_a_freed_id_is_reused() {
        let Some(mut be) = evidence() else { return };
        let (_, sb) = trace_of(&[0xE3A0_0001, 0xE12F_FF1E]);
        let a = be.compile(&sb).unwrap();
        let b = be.compile(&sb).unwrap();
        be.release(a);
        assert_eq!(be.compile(&sb), Some(a), "the freed slot is reused");
        be.set_code_cap(1);
        assert_eq!(be.compile(&sb), None, "full: the trace stays on tier 2");
        be.release(a);
        be.release(b);
        assert!(be.compile(&sb).is_some(), "the reset module has room again");
        assert_eq!(be.compile(&sb), None, "and the cap still applies");
    }

    #[test]
    fn a_trace_that_does_not_end_in_an_exit_is_declined() {
        let Some(mut be) = evidence() else { return };
        let mut sb = tiny_trace(0x1000, &[(0x1000, 1)]);
        sb.uops = Box::new([]);
        assert_eq!(be.compile(&sb), None);
        assert_eq!(be.live(), 0);
    }
}
