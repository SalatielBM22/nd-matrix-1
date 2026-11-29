//! OWNER: W3-NINT. The driver around native code: the closed product gate, `until` and `stop`
//! in the page of a trace (I7), a trace that opens with an unsupported uop, an armed idle-v2
//! watch, and `Send`. The programs and the comparison are those of `difftest.rs`.

use super::difftest::{case, run, same, state, Tally, Tier};
use crate::machine::sb::native::{host_runs_native, NativeBackend};
use crate::machine::sb::testgen::{machine_with, random_program, tiny_loop, CODE};
use crate::machine::sb::testkit::{snapshot, Rng};
use crate::machine::sb::SbState;

/// `true` when the host runs native code; else asserts the fallback and says why the test has
/// nothing to compare.
fn evidence_host() -> bool {
    if !host_runs_native() {
        println!("skipped: this host cannot run native code (the fallback is asserted)");
        super::emit::testing::assert_fallback();
    }
    host_runs_native()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closed_gate_runs_the_interpreter() {
        for case_no in 0..20u64 {
            let words = random_program(&mut Rng::new((case_no + 100) << 1), 64);
            let t0 = run(Tier::T0, 0, &words, case_no, 200, 0, None);
            let gated = run(Tier::T3Gated, 0, &words, case_no, 200, 0, None);
            same("the gated tier 3", &t0, &gated).unwrap();
            assert_eq!(
                gated.native_enters > 0 || gated.native_traces > 0,
                gated.native_enters > 0 && super::super::available(),
                "no backend, no native entries"
            );
            if !super::super::available() {
                assert_eq!((gated.native_enters, gated.native_traces), (0, 0));
            }
        }
    }

    #[test]
    fn the_machine_stays_send_with_the_native_feature() {
        fn is_send<T: Send>() {}
        is_send::<crate::machine::Machine>();
        is_send::<SbState>();
        is_send::<NativeBackend>();
    }

    #[test]
    fn until_and_stop_in_the_page_of_a_trace_keep_it_out_of_native_code() {
        if !evidence_host() {
            return;
        }
        let words = tiny_loop();
        let mut t = Tally::default();
        for (until, stop) in [
            (CODE + 12, None),
            (0, Some(CODE + 28)),
            (CODE + 4, Some(CODE + 8)),
            (CODE + 16, Some(CODE + 20)),
        ] {
            case(&words, 3, 0, 100, until, stop, &mut t).unwrap();
        }
        // I7: no trace of a page that holds `until` or `stop` is entered, native or not
        assert_eq!((t.cases, t.native_enters), (4, 0), "{t:?}");
        assert!(t.native_traces > 0, "the traces were compiled: {t:?}");
        // an address elsewhere does not keep the loop out of native code
        case(&words, 3, 0, 100, 0x4000_0000, Some(0x4000_0004), &mut t).unwrap();
        assert!(t.native_enters > 0, "{t:?}");
    }

    #[test]
    fn a_trace_that_starts_with_an_unsupported_uop_stays_on_tier_2_and_a_later_one_steps() {
        if !evidence_host() {
            return;
        }
        // swp r1,r2,[r3] ; b . : native code would leave at once, the trace stays on tier 2
        let only = [0xE103_1092, 0xEAFF_FFFE];
        let t3 = run(Tier::T3, 0, &only, 1, 50, 0, None);
        assert_eq!(
            t3.entry_native,
            Some(false),
            "the swp trace is not native: {t3:?}"
        );
        same(
            "the swp loop",
            &run(Tier::T0, 0, &only, 1, 50, 0, None),
            &t3,
        )
        .unwrap();
        // mov r0,#5 ; swp ; mov r0,#9 ; b . : the swp is stepped by the interpreter
        let later = [0xE3A0_0005, 0xE103_1092, 0xE3A0_0009, 0xEAFF_FFFE];
        let (t0, t3) = (
            run(Tier::T0, 0, &later, 1, 50, 0, None),
            run(Tier::T3, 0, &later, 1, 50, 0, None),
        );
        assert_eq!(t3.entry_native, Some(true), "{t3:?}");
        assert!(t3.native_slow_exits >= 1, "the swp was stepped: {t3:?}");
        same("the partly native trace", &t0, &t3).unwrap();
    }

    #[test]
    fn an_armed_watch_keeps_native_code_out_and_the_result_equals_tier_2() {
        use crate::machine::sb::run::run_fast;
        use crate::machine::sb::Watch;
        if !evidence_host() {
            return;
        }
        let mut seen = Vec::new();
        for tier in [Tier::T2, Tier::T3] {
            let mut m = machine_with(&tiny_loop(), 7, true);
            let mut sb = state(tier, 0);
            sb.watch = Watch {
                armed: true,
                hit: false,
                pc: CODE + 24,
            };
            let fault = run_fast(&mut m, &mut sb, 100, 0, u32::MAX);
            seen.push((snapshot(&m, fault), sb.watch.hit, sb.stats.native_enters));
        }
        assert_eq!(seen[0].0.diff(&seen[1].0), None);
        assert_eq!((seen[0].1, seen[1].1), (true, true), "the watch fired");
        assert_eq!(seen[1].2, 0, "an armed watch never enters native code");
    }
}
