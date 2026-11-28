//! OWNER: W2-XCORE. The flat dispatch loop of the tier-2 executor.
//!
//! One `match u.kind` over every defined uop id (`0..=95` through `exec_alu::table::flat_dp!`, the
//! rest listed below), each arm the same inline function the family entry points use
//! (`exec_dp`, `exec_mem`, `exec_flow` are thin matches over those functions, so the unit tests,
//! the mutation sites and the differential suites that call them cover this loop too). Against the
//! family-then-kind dispatch it replaces, a uop costs one jump-table dispatch, the flag nibble and
//! the loop state stay in registers across arms, and the hot control uops (`PRED`, `GUARD`,
//! `LOOP_BACK`, `EXIT*`, the fused guards) need no `Step` round trip.
//!
//! Next-uop convention: `next` (the slice of uops still to run) starts as the tail after the current
//! uop; an arm that jumps (`PRED`, `LOOP_BACK`, a control uop through `exec_flow`) assigns it, an
//! arm that leaves does `break exit_index`.
//!
//! Exactness: `the_flat_loop_equals_the_family_entry_points` runs every defined kind through this
//! loop and through `exec_dp`/`exec_mem`/`exec_flow` on random states; `exec/kinds.rs` runs every
//! id (and demands that the others panic).

use crate::cpu::Cpu;
use crate::machine::sb::bus::SbBus;
use crate::machine::sb::exec::prof;
use crate::machine::sb::exec_alu::{
    self, add_imm, add_reg, cmp_imm, cmp_reg, mov_imm, mov_reg, mvn_imm, orr_imm, sub_imm, sub_reg,
    table::flat_dp, tst_imm, tst_reg,
};
use crate::machine::sb::exec_flow::fast;
use crate::machine::sb::exec_flow::{
    self, fused, guard_hit, guard_reg_hit, loop_back, mutant, pred_skip, Lap, Step,
};
use crate::machine::sb::exec_mem::{self, block, half, single};
use crate::machine::sb::uop::{k, Sb};

/// Whether a store of uop `u` ends the trace when it made code stale (I6; mutation sites 450, 458).
#[inline(always)]
fn store_leaves<B: SbBus>(bus: &B, u: &crate::machine::sb::uop::Uop) -> bool {
    let ends = if mutant(458) {
        matches!(u.kind, k::STR_IMM | k::STM)
    } else {
        true
    };
    ends && bus.stale() && !mutant(450)
}

/// Run `sb` from its first uop until an exit; returns the exit index. `f` is the flag nibble
/// (I4), `lap` the loop accumulator.
#[inline(always)]
pub(super) fn run_loop<B: SbBus>(
    cpu: &mut Cpu,
    bus: &mut B,
    sb: &Sb,
    f: &mut u8,
    lap: &mut Lap,
) -> usize {
    let uops = &*sb.uops;
    // `rest` is the slice of uops still to run, `u` its first element: a step is a slice split,
    // a skip or a jump is a slice of `uops`, and the index is only rebuilt on the cold paths
    let mut rest = uops;
    loop {
        let Some((u, tail)) = rest.split_first() else {
            unreachable!("a trace ends with a terminal uop ({} uops)", uops.len());
        };
        prof::count(u.kind);
        #[cfg(test)]
        crate::machine::sb::loopshape::note_dispatch();
        let mut next = tail;
        // a macro for the arms that share one shape: a memory uop, a store that may end the trace
        macro_rules! load {
            ($call:expr) => {{
                $call;
            }};
        }
        macro_rules! store {
            ($call:expr) => {{
                $call;
                if store_leaves(bus, u) {
                    break u.exit_idx();
                }
            }};
        }
        flat_dp!(u, &mut cpu.r, &mut *f, {
            k::MOV_IMM => mov_imm(&mut cpu.r, u),
            k::MOV_REG => mov_reg(&mut cpu.r, u),
            k::MVN_IMM => mvn_imm(&mut cpu.r, u),
            k::ADD_IMM => add_imm(&mut cpu.r, u),
            k::SUB_IMM => sub_imm(&mut cpu.r, u),
            k::ADD_REG => add_reg(&mut cpu.r, u),
            k::SUB_REG => sub_reg(&mut cpu.r, u),
            k::CMP_IMM => cmp_imm(&cpu.r, f, u),
            k::CMP_REG => cmp_reg(&cpu.r, f, u),
            k::TST_IMM => tst_imm(&cpu.r, f, u),
            k::TST_REG => tst_reg(&cpu.r, f, u),
            k::ORR_IMM => orr_imm(&mut cpu.r, u),
            k::MUL..=k::MLAS => {
                let id = u.kind - k::MUL;
                exec_alu::exec_mul_flat(&mut cpu.r, f, u, id);
            }
            k::LDR_IMM => load!(single::<B, true, false, false>(&mut cpu.r, bus, u)),
            k::LDRB_IMM => load!(single::<B, true, true, false>(&mut cpu.r, bus, u)),
            k::STR_IMM => store!(single::<B, false, false, false>(&mut cpu.r, bus, u)),
            k::STRB_IMM => store!(single::<B, false, true, false>(&mut cpu.r, bus, u)),
            k::LDR_REG => load!(single::<B, true, false, true>(&mut cpu.r, bus, u)),
            k::LDRB_REG => load!(single::<B, true, true, true>(&mut cpu.r, bus, u)),
            k::STR_REG => store!(single::<B, false, false, true>(&mut cpu.r, bus, u)),
            k::STRB_REG => store!(single::<B, false, true, true>(&mut cpu.r, bus, u)),
            k::LDRH => load!(half::<B, { k::LDRH }>(&mut cpu.r, bus, u)),
            k::LDRSH => load!(half::<B, { k::LDRSH }>(&mut cpu.r, bus, u)),
            k::LDRSB => load!(half::<B, { k::LDRSB }>(&mut cpu.r, bus, u)),
            k::STRH => store!(half::<B, { k::STRH }>(&mut cpu.r, bus, u)),
            k::LDRD => load!(half::<B, { k::LDRD }>(&mut cpu.r, bus, u)),
            k::STRD => store!(half::<B, { k::STRD }>(&mut cpu.r, bus, u)),
            k::LDM => load!(block::<B, true>(&mut cpu.r, bus, u)),
            k::STM => store!(block::<B, false>(&mut cpu.r, bus, u)),
            k::LDR_ABS => load!(exec_mem::ldr_abs(&mut cpu.r, bus, u)),
            k::PRED => next = &tail[pred_skip(u, *f)..],
            k::GUARD => {
                if guard_hit(u, *f) {
                    break u.exit_idx();
                }
            }
            k::GUARD_REG_EQ => {
                if guard_reg_hit(&cpu.r, u) {
                    break u.exit_idx();
                }
            }
            k::LOOP_BACK => match loop_back(&mut cpu.r, sb, u, lap) {
                Step::Next(n) => next = &uops[n..],
                Step::Exit(e) => break e,
            },
            k::EXIT | k::EXIT_REG | k::EXIT_REG_ARM => break u.exit_idx(),
            k::CMP_GUARD_I | k::CMP_GUARD_R | k::TST_GUARD_I => {
                if fused::cmp_guard(&mut cpu.r, f, u) {
                    break u.exit_idx();
                }
            }
            k::MOV_PAIR => fused::mov_pair(&mut cpu.r, u),
            k::LDR_PAIR => fused::ldr_pair(&mut cpu.r, bus, u),
            // the profile-driven classes run here, without the call and the `Step` of `exec_flow`;
            // anything else (and every `MRS`, `MSR_C`) goes through it
            k::GENERIC if {
                bus.set_pc(u.pc);
                fast::pure(&mut cpu.r, f, u.imm)
            } =>
            {
                // the arm stores nothing, but a trace that starts with `stale_code` non-empty (the
                // I6 probes do) leaves at every `GENERIC`, so the check stays
                if bus.stale() && !mutant(406) {
                    break u.exit_idx();
                }
            }
            k::GENERIC_END if {
                bus.set_pc(u.pc);
                fast::ender(cpu, bus, *f, u)
            } =>
            {
                break u.exit_idx();
            }
            k::GENERIC | k::GENERIC_END | k::MRS | k::MSR_C => {
                let i = uops.len() - rest.len();
                match exec_flow::exec_flow(cpu, bus, sb, i, f, lap) {
                    Step::Next(n) => next = &uops[n..],
                    Step::Exit(e) => break e,
                }
            }
            kind => unreachable!("unknown uop kind {kind}"),
        });
        rest = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::exec::run_sb;
    use crate::machine::sb::exec_alu::exec_dp;
    use crate::machine::sb::exec_mem::{exec_mem, F_P, F_REG, F_U, F_WB};
    use crate::machine::sb::testkit::Rng;
    use crate::machine::sb::uop::{pack_flags, Exit, ExitKind, Uop};
    use crate::machine::SysBus;

    const PC: u32 = 0x1000;
    const DATA: u32 = 0x9000_0000;

    /// `uop` then a terminal `EXIT`: exit 0 is the terminal, exit 1 the early (stale) exit.
    fn trace(uop: Uop) -> Sb {
        let exits = vec![
            Exit::new(ExitKind::Direct, 1, PC, PC + 4),
            Exit::new(ExitKind::Stale, 1, PC, PC + 4),
        ];
        Sb::from_parts(PC, 1, vec![uop, Uop::exit(0, PC)], exits, vec![(PC, 0)]).unwrap()
    }

    fn random_machine(rng: &mut Rng) -> (Cpu, SysBus) {
        let mut cpu = Cpu::new();
        for r in cpu.r.iter_mut().take(15) {
            *r = rng.biased();
        }
        cpu.r[1] = DATA + 16 + rng.below(0x400);
        cpu.set_cpsr(rng.next() & 0xF800_0000 | 0x13);
        let mut bus = SysBus::new();
        for i in 0..64 {
            bus.mem.write32(DATA + 4 * i, rng.next());
        }
        (cpu, bus)
    }

    /// Every data-processing id (generic, specialised, multiply) through the flat loop equals
    /// `exec_dp` on random operands and flags.
    #[test]
    fn the_flat_loop_equals_the_family_entry_points_for_data_processing() {
        let mut rng = Rng::new(0xF1A7_0001);
        for kind in (0..=255u8).filter(|k| k::family(*k) == k::Family::Dp) {
            for case in 0..60 {
                let (cpu, bus) = random_machine(&mut rng);
                let mut u = Uop::new(kind, PC);
                (u.rd, u.rn, u.rm, u.rs) = (
                    rng.below(15) as u8,
                    rng.below(15) as u8,
                    rng.below(15) as u8,
                    rng.below(15) as u8,
                );
                u.sh = rng.below(256) as u8;
                u.imm = rng.biased();
                if (64..96).contains(&kind) {
                    u.sh &= 0xE0; // register-specified shift: only the type is used
                }
                let mut a = cpu.clone();
                let mut f = pack_flags(&a);
                exec_dp(&mut a.r, &mut f, &u);
                let (mut c, mut cbus) = (cpu, bus);
                let mut left = 4u64;
                run_sb(&mut c, &mut cbus, &trace(u), &mut left, false);
                let mut want = a.r;
                want[15] = c.r[15];
                assert_eq!(c.r, want, "kind {kind} case {case}");
                assert_eq!(pack_flags(&c), f, "kind {kind} case {case}: flags");
            }
        }
    }

    /// A `GENERIC` the fast arm runs still leaves through its early exit when code went stale
    /// (I6: the dead-flag pass relies on it, `fuse::kills`).
    #[test]
    fn a_generic_run_by_a_fast_arm_leaves_through_its_early_exit_when_code_is_stale() {
        let mut u = Uop::generic(0xE0C7_6594, PC, 1); // smull r6, r7, r4, r5
        u.n = 1;
        let sb = trace(u);
        for stale in [false, true] {
            let mut rng = Rng::new(7);
            let (mut cpu, mut bus) = random_machine(&mut rng);
            if stale {
                bus.mem.stale_code.push(5);
            }
            let out = run_sb(&mut cpu, &mut bus, &sb, &mut 4, false);
            assert_eq!(
                out.exit,
                u16::from(stale),
                "stale = {stale}: exit 1 is the early exit"
            );
        }
    }

    /// Every memory id through the flat loop equals `exec_mem` plus the stale rule: registers
    /// and the memory image.
    #[test]
    fn the_flat_loop_equals_the_family_entry_points_for_memory() {
        let mut rng = Rng::new(0xF1A7_0002);
        for kind in (0..=255u8).filter(|k| k::family(*k) == k::Family::Mem) {
            for case in 0..60 {
                let (cpu, bus) = random_machine(&mut rng);
                let mut u = Uop::new(kind, PC);
                (u.rd, u.rn, u.rm) = (rng.below(13) as u8, 1, rng.below(13) as u8);
                u.rs = (rng.below(8) as u8 & (F_U | F_P | F_WB))
                    | if kind >= k::LDRH {
                        (rng.below(2) as u8) * F_REG
                    } else {
                        0
                    };
                u.imm = rng.below(0x100);
                if matches!(kind, k::LDM | k::STM) {
                    u.imm = rng.below(0x2000) & !(1 << 1) | 0x14; // a short list that avoids r1
                    u.sh = u.imm.count_ones() as u8;
                    u.rs &= F_U | F_P | F_WB;
                }
                if kind == k::LDR_ABS {
                    u.imm = DATA + 4 * rng.below(16);
                }
                if kind == k::LDRD || kind == k::STRD {
                    u.rd &= !1; // an even pair that stays below r13
                }
                let (mut a, mut abus) = (cpu.clone(), bus.clone());
                exec_mem(&mut a.r, &mut abus, &u);
                let (mut c, mut cbus) = (cpu, bus);
                let mut left = 4u64;
                run_sb(&mut c, &mut cbus, &trace(u), &mut left, false);
                let mut want = a.r;
                want[15] = c.r[15];
                assert_eq!(c.r, want, "kind {kind} case {case}");
                assert_eq!(
                    cbus.mem.state_hash(),
                    abus.mem.state_hash(),
                    "kind {kind} case {case}: memory"
                );
            }
        }
    }
}
