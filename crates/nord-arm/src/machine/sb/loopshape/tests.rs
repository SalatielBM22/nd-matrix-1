//! OWNER: W3-LOOP (tests). Unit tests of `loopshape.rs`: the classification, the closed form
//! against lap-by-lap iteration, the skip and the test counters.

use super::*;
use crate::machine::sb::testgen::asm::{self, AL};
use crate::machine::sb::trace::{build, BuildOpts};
use crate::machine::sb::uop::Sb;
use crate::machine::sb::SbConfig;
use crate::mem::Mem;

const C: u32 = 0xC000_0000;

/// The trace built at `C` over `words`, with the fusing passes on or off.
pub(super) fn trace(words: &[u32], fuse: bool) -> Sb {
    let mut m = Mem::new();
    for (i, w) in words.iter().enumerate() {
        m.write32(C + 4 * i as u32, *w);
    }
    let cfg = SbConfig {
        fuse,
        ..SbConfig::on()
    };
    build(&mut m, C, &BuildOpts::from(&cfg)).expect("a trace")
}

fn counted(words: &[u32], fuse: bool) -> Counted {
    match trace(words, fuse).shape {
        LoopShape::Counted(c) => c,
        other => panic!("expected a counted loop, got {other:?}"),
    }
}

#[test]
fn subs_bne_is_a_falling_counter_to_zero() {
    let w = [asm::sub_imm(true, 3, 3, 2), asm::branch(1, false, C + 4, C)];
    for fuse in [false, true] {
        let c = counted(&w, fuse);
        assert_eq!(
            c,
            Counted {
                reg: 3,
                down: true,
                step: 2,
                limit: 0,
                at_least: false,
                lap: 2
            }
        );
    }
}

#[test]
fn add_cmp_bne_and_blo_unfused_and_fused_are_rising_counters() {
    for (cond, at_least) in [(1, false), (3, true)] {
        let w = [
            asm::add_imm(false, 0, 0, 4),
            asm::cmp_imm(0, 100),
            asm::branch(cond, false, C + 8, C),
        ];
        for fuse in [false, true] {
            let c = counted(&w, fuse);
            assert_eq!(
                (c.reg, c.down, c.step, c.limit, c.at_least, c.lap),
                (0, false, 4, 100, at_least, 3),
                "cond {cond} fuse {fuse}"
            );
        }
    }
    // sub;cmp #0;bne is the same counter with T = 0
    let w = [
        asm::sub_imm(false, 1, 1, 3),
        asm::cmp_imm(1, 0),
        asm::branch(1, false, C + 8, C),
    ];
    assert!(counted(&w, true).down && counted(&w, false).down);
}

#[test]
fn a_poll_loop_is_recognised_and_a_load_that_changes_more_is_not() {
    let br = asm::branch(1, false, C + 8, C);
    let poll = [asm::ldr(1, 2, 0), asm::cmp_imm(1, 0), br];
    for fuse in [false, true] {
        assert_eq!(trace(&poll, fuse).shape, LoopShape::Poll);
    }
    // the destination is the base: the load moves the pointer
    let w = [asm::ldr(1, 1, 0), asm::cmp_imm(1, 0), br];
    assert_eq!(trace(&w, true).shape, LoopShape::Other);
    // a write-back load changes the base every lap
    let wb = asm::ldst_imm(true, false, true, true, 2, 1, 4);
    let w = [wb, asm::cmp_imm(1, 0), br];
    assert_eq!(trace(&w, true).shape, LoopShape::Other);
}

#[test]
fn everything_else_is_other() {
    let br = |from: u32| asm::branch(1, false, from, C);
    for (name, w) in [
        (
            "no loop",
            vec![
                asm::add_imm(false, 0, 0, 1),
                asm::branch(AL, false, C + 4, C + 40),
            ],
        ),
        ("b .", vec![asm::branch(AL, false, C, C)]),
        (
            "extra uop",
            vec![
                asm::add_imm(false, 5, 5, 1),
                asm::sub_imm(true, 0, 0, 1),
                br(C + 8),
            ],
        ),
        (
            "extra uop after the guard",
            vec![
                asm::sub_imm(true, 0, 0, 1),
                asm::branch(0, false, C + 4, C + 40),
                asm::add_imm(false, 5, 5, 1),
                asm::branch(AL, false, C + 12, C),
            ],
        ),
        ("step 0", vec![asm::sub_imm(true, 0, 0, 0), br(C + 4)]),
        (
            "other register",
            vec![asm::sub_imm(true, 1, 0, 1), br(C + 4)],
        ),
        (
            "signed exit",
            vec![
                asm::sub_imm(true, 0, 0, 1),
                asm::branch(12, false, C + 4, C),
            ],
        ),
        (
            "falling at-least",
            vec![
                asm::sub_imm(false, 0, 0, 1),
                asm::cmp_imm(0, 9),
                asm::branch(3, false, C + 8, C),
            ],
        ),
        (
            "compare of another register",
            vec![asm::add_imm(false, 0, 0, 1), asm::cmp_imm(1, 9), br(C + 8)],
        ),
        (
            "conditional update",
            vec![0x1280_0001, asm::cmp_imm(0, 9), br(C + 8)],
        ),
    ] {
        for fuse in [false, true] {
            assert_eq!(
                trace(&w, fuse).shape,
                LoopShape::Other,
                "{name} fuse {fuse}"
            );
        }
    }
}

/// The suite of the classification (replayed under mutants by `kills.rs`).
pub(super) fn shapes() {
    subs_bne_is_a_falling_counter_to_zero();
    add_cmp_bne_and_blo_unfused_and_fused_are_rising_counters();
    a_poll_loop_is_recognised_and_a_load_that_changes_more_is_not();
    everything_else_is_other();
}

/// The suite of the closed form (replayed under mutants by `kills.rs`).
pub(super) fn closed_form() {
    the_safe_laps_are_exactly_the_laps_that_continue_without_wrapping();
    skip_leaves_room_for_one_real_lap_and_reports_the_instructions();
}

/// The counter after each lap, by running the loop one lap at a time.
fn laps(c: &Counted, c0: u32, n: u64) -> Vec<u32> {
    let mut v = c0;
    (0..n)
        .map(|_| {
            v = if c.down {
                v.wrapping_sub(c.step)
            } else {
                v.wrapping_add(c.step)
            };
            v
        })
        .collect()
}

fn leaves(c: &Counted, v: u32) -> bool {
    if c.at_least {
        v >= c.limit
    } else {
        v == c.limit
    }
}

#[test]
fn the_safe_laps_are_exactly_the_laps_that_continue_without_wrapping() {
    let mut checked = 0;
    for down in [true, false] {
        for at_least in [false, true] {
            if down && at_least {
                continue;
            }
            for step in [1u32, 2, 3, 7, 16, 100] {
                for limit in [0u32, 1, 5, 9, 40, 99, 100] {
                    for c0 in (0u32..130).chain([u32::MAX - 200, u32::MAX - 3, u32::MAX]) {
                        let c = Counted {
                            reg: 0,
                            down,
                            step,
                            limit,
                            at_least,
                            lap: 2,
                        };
                        let j = c.safe_laps(c0);
                        // wrap-free, brute force over the next 140 laps
                        let mut want = 0u64;
                        let mut v = c0 as i128;
                        for _ in 0..140 {
                            v += if down { -(step as i128) } else { step as i128 };
                            if !(0..=u32::MAX as i128).contains(&v) || leaves(&c, v as u32) {
                                break;
                            }
                            want += 1;
                        }
                        assert_eq!(j.min(140), want, "{c:?} from {c0}");
                        if j > 0 && j <= 140 {
                            let after = laps(&c, c0, j);
                            assert!(after.iter().all(|v| !leaves(&c, *v)));
                            assert_eq!(c.advance(c0, j), *after.last().unwrap());
                        }
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 3000);
}

#[test]
fn skip_leaves_room_for_one_real_lap_and_reports_the_instructions() {
    let c = Counted {
        reg: 4,
        down: true,
        step: 1,
        limit: 0,
        at_least: false,
        lap: 2,
    };
    let shape = LoopShape::Counted(c);
    let mut r = [0u32; 16];
    r[4] = 1000;
    // budget 100 at entry, one lap done (acc 2), n_guest 2: (100 - 2 - 2) / 2 = 48 laps
    let skipped = skip(&shape, &mut r, 100, 2, 2);
    assert_eq!((skipped, r[4]), (96, 952));
    assert!(100 >= 2 + skipped + 2, "a whole lap still fits");
    // no room, or no skip for the other shapes
    r[4] = 1000;
    assert_eq!(skip(&shape, &mut r, 4, 2, 2), 0);
    assert_eq!(skip(&LoopShape::Poll, &mut r, 100, 2, 2), 0);
    assert_eq!(skip(&LoopShape::Other, &mut r, 100, 2, 2), 0);
    assert_eq!(r[4], 1000);
    // a counter about to leave is not skipped past the exit lap
    r[4] = 3;
    assert_eq!(skip(&shape, &mut r, 1_000, 2, 2), 4);
    assert_eq!(
        r[4], 1,
        "two laps skipped: the third (r4 = 1 -> 0) leaves for real"
    );
}

#[test]
fn the_test_counters_count_and_the_switch_turns_the_skip_off() {
    stats_reset();
    note_dispatch();
    note_dispatch();
    assert_eq!(stats(), (2, 0));
    let c = Counted {
        reg: 0,
        down: true,
        step: 1,
        limit: 0,
        at_least: false,
        lap: 2,
    };
    let mut r = [0u32; 16];
    r[0] = 50;
    without_skip(|| assert_eq!(skip(&LoopShape::Counted(c), &mut r, 1000, 2, 2), 0));
    assert_eq!(skip(&LoopShape::Counted(c), &mut r, 1000, 2, 2), 98);
    assert_eq!(stats(), (2, 49));
    stats_reset();
    assert_eq!(stats(), (0, 0));
}
