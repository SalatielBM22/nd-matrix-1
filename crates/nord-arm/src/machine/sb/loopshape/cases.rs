//! OWNER: W3-LOOP (tests). The loop programs of the differential suites: counted loops of every
//! form, the shapes that must not be skipped, and the five loops of the spec's counter rows.

use super::LoopShape;
use crate::machine::sb::testgen::asm::{self, AL};
use crate::machine::sb::testgen::{machine_from, Program, CODE};
use crate::machine::sb::SbConfig;

pub(super) const NE: u32 = 1;
pub(super) const EQ: u32 = 0;
pub(super) const LO: u32 = 3;

/// What a case is expected to classify as at its loop head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    Counted,
    Poll,
    Other,
}

/// A loop program: `words` at [`CODE`], the registers it starts with, and the shape of the trace
/// built at word `head`.
pub(super) struct Case {
    pub name: String,
    pub program: Program,
    pub head: u32,
    pub want: Want,
}

fn at(i: u32) -> u32 {
    CODE + 4 * i
}

/// `b<cond>` from word `from` to word `to`.
fn br(cond: u32, from: u32, to: u32) -> u32 {
    asm::branch(cond, false, at(from), at(to))
}

/// `b .` at word `i`.
fn halt(i: u32) -> u32 {
    br(AL, i, i)
}

fn case(name: &str, words: &[u32], regs: &[(usize, u32)], head: u32, want: Want) -> Case {
    let mut program = Program::flat(words, 11);
    for (r, v) in regs {
        program.regs[*r] = *v;
    }
    Case {
        name: name.to_string(),
        program,
        head,
        want,
    }
}

/// Counted loops of the four forms with counters that hit the limit, miss it, start past it and
/// wrap, then the shapes that must not be skipped.
pub(super) fn cases() -> Vec<Case> {
    let mut v = Vec::new();
    for (k, c0) in [
        (1, 1),
        (1, 2),
        (1, 7),
        (1, 150),
        (2, 150),
        (2, 151),
        (3, 1000),
        (1, 0),
        (1, 1 << 31),
    ] {
        let w = [asm::sub_imm(true, 0, 0, k), br(NE, 1, 0), halt(2)];
        v.push(case(
            &format!("subs/bne k{k} from {c0}"),
            &w,
            &[(0, c0)],
            0,
            Want::Counted,
        ));
    }
    for (k, t, c0) in [(1, 5, 100), (3, 7, 100), (3, 8, 100), (2, 0, 3), (1, 0, 40)] {
        let w = [
            asm::sub_imm(false, 0, 0, k),
            asm::cmp_imm(0, t),
            br(NE, 2, 0),
            halt(3),
        ];
        v.push(case(
            &format!("sub/cmp/bne k{k} T{t} from {c0}"),
            &w,
            &[(0, c0)],
            0,
            Want::Counted,
        ));
    }
    for (k, t, c0) in [
        (1, 100, 0),
        (2, 100, 1),
        (5, 100, 10),
        (1, 3, 50),
        (1, 5, 0xFFFF_FFF0),
        (1, 200, 0),
    ] {
        let w = [
            asm::add_imm(false, 0, 0, k),
            asm::cmp_imm(0, t),
            br(NE, 2, 0),
            halt(3),
        ];
        v.push(case(
            &format!("add/cmp/bne k{k} T{t} from {c0:#x}"),
            &w,
            &[(0, c0)],
            0,
            Want::Counted,
        ));
    }
    for (k, t, c0) in [
        (1, 100, 0),
        (7, 100, 3),
        (1, 100, 200),
        (4, 255, 0),
        (1, 100, 99),
    ] {
        let w = [
            asm::add_imm(false, 0, 0, k),
            asm::cmp_imm(0, t),
            br(LO, 2, 0),
            halt(3),
        ];
        v.push(case(
            &format!("add/cmp/blo k{k} T{t} from {c0}"),
            &w,
            &[(0, c0)],
            0,
            Want::Counted,
        ));
    }
    // a loop entered after a prologue: the first trace ends at the head, the second is the loop
    let w = [
        asm::mov_imm(5, 1),
        asm::NOP,
        asm::sub_imm(true, 0, 0, 1),
        br(NE, 3, 2),
        halt(4),
    ];
    v.push(case(
        "subs/bne after a prologue",
        &w,
        &[(0, 90)],
        2,
        Want::Counted,
    ));
    // the loop rewrites the instruction that counts (step 1 -> 5) once it has run down
    let w = [
        asm::sub_imm(true, 0, 0, 1),
        br(NE, 1, 0),
        asm::str(6, 7, 0),
        asm::mov_imm(0, 50),
        br(AL, 4, 0),
    ];
    let regs = [(0, 40), (6, asm::sub_imm(true, 0, 0, 5)), (7, CODE)];
    v.push(case(
        "subs/bne rewritten after the loop",
        &w,
        &regs,
        0,
        Want::Counted,
    ));
    // not counters
    let w = [
        asm::sub_imm(true, 0, 0, 1),
        br(EQ, 1, 4),
        asm::add_imm(false, 5, 5, 1),
        br(AL, 3, 0),
        halt(4),
    ];
    v.push(case(
        "an extra update after the guard",
        &w,
        &[(0, 60)],
        0,
        Want::Other,
    ));
    let w = [
        asm::add_imm(false, 5, 5, 1),
        asm::sub_imm(true, 0, 0, 1),
        br(NE, 2, 0),
        halt(3),
    ];
    v.push(case(
        "an extra update before the counter",
        &w,
        &[(0, 60)],
        0,
        Want::Other,
    ));
    let w = [
        asm::sub_imm(true, 0, 0, 1),
        asm::str(4, 10, 0),
        br(NE, 2, 0),
        halt(3),
    ];
    v.push(case(
        "a store into the code page",
        &w,
        &[(0, 30)],
        0,
        Want::Other,
    ));
    let w = [
        asm::ldst_imm(true, false, false, false, 8, 3, 4),
        asm::ldst_imm(false, false, false, false, 9, 3, 4),
        asm::sub_imm(true, 0, 0, 1),
        br(NE, 3, 0),
        halt(4),
    ];
    let mut memcpy = case("memcpy", &w, &[(0, 60)], 0, Want::Other);
    memcpy.program.fill = Some(7);
    v.push(memcpy);
    let w = [asm::ldr(1, 8, 0), asm::cmp_imm(1, 0), br(EQ, 2, 0), halt(3)];
    v.push(case("poll on zero RAM", &w, &[], 0, Want::Poll));
    let mut poll = case(
        "poll on nonzero RAM",
        &[asm::ldr(1, 8, 0), asm::cmp_imm(1, 0), br(NE, 2, 0), halt(3)],
        &[],
        0,
        Want::Poll,
    );
    poll.program.fill = Some(5);
    v.push(poll);
    v
}

/// The shape of the trace built at `case.head`.
pub(super) fn shape_of(c: &Case) -> LoopShape {
    let m = machine_from(&c.program, true);
    let mut mem = m.bus.mem.clone();
    let cfg = SbConfig::on();
    crate::machine::sb::trace::build(&mut mem, at(c.head), &(&cfg).into())
        .expect("a trace at the head")
        .shape
}

/// `cmp r0,#(imm8 ror 2 * rot)`.
fn cmp_rot(imm8: u32, rot: u32) -> u32 {
    asm::dp_imm(AL, 10, true, 0, 0, rot, imm8)
}

/// The loops of the spec rows: 1,000 to 3,000 laps each, ending in `b .` (the run stops there).
pub(super) fn measured() -> Vec<(&'static str, Program, u64)> {
    let mut v = Vec::new();
    let mut add = |name, words: &[u32], r0: u32, laps: u64| {
        let mut p = Program::flat(words, 11);
        p.regs[0] = r0;
        v.push((name, p, laps));
    };
    add(
        "subs rc,rc,#1 ; bne",
        &[asm::sub_imm(true, 0, 0, 1), br(NE, 1, 0), halt(2)],
        1000,
        1000,
    );
    add(
        "subs rc,rc,#3 ; bne",
        &[asm::sub_imm(true, 0, 0, 3), br(NE, 1, 0), halt(2)],
        3000,
        1000,
    );
    add(
        "sub rc,rc,#1 ; cmp rc,#0 ; bne",
        &[
            asm::sub_imm(false, 0, 0, 1),
            asm::cmp_imm(0, 0),
            br(NE, 2, 0),
            halt(3),
        ],
        1000,
        1000,
    );
    add(
        "add rc,rc,#1 ; cmp rc,#1024 ; bne",
        &[
            asm::add_imm(false, 0, 0, 1),
            cmp_rot(1, 11),
            br(NE, 2, 0),
            halt(3),
        ],
        0,
        1024,
    );
    add(
        "add rc,rc,#4 ; cmp rc,#1024 ; blo",
        &[
            asm::add_imm(false, 0, 0, 4),
            cmp_rot(1, 11),
            br(LO, 2, 0),
            halt(3),
        ],
        0,
        256,
    );
    v
}

#[test]
fn the_cases_classify_as_declared() {
    let all = cases();
    assert!(all.len() >= 30);
    for c in &all {
        let got = match shape_of(c) {
            LoopShape::Counted(_) => Want::Counted,
            LoopShape::Poll => Want::Poll,
            LoopShape::Other => Want::Other,
        };
        assert_eq!(got, c.want, "{}", c.name);
    }
}
