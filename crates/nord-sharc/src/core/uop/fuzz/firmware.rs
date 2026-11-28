//! The real firmware passes in lockstep, and the lockstep driver shown able to fail.
//!
//! OWNER: W3-FUZZ. `verify::lockstep::firmware_lockstep` boots the user's own ORG Core2 and PNO
//! Core2 images (`NORD_UOP_FW`, never in git) and compares the engine with the interpreter every
//! chunk. The tests that need the images print why they skipped. A skipped test proves nothing, so
//! the driver itself (`lockstep_pass`) is also run on a synthetic poll program with a wrong
//! handler planted (`scenario::plant`, the classes of `verify::mutate`): the lockstep must name
//! the planted field. With the images present the same wrong handler is planted in the real
//! engine core and must be found there too.
use super::scenario::plant;
use crate::core::uop::config::UopConfig;
use crate::core::uop::verify::gen::{fill_state, Rng};
use crate::core::uop::verify::lockstep::{
    firmware_lockstep, lockstep_pass, Failure, Outcome, FIRMWARE_ENV,
};
use crate::core::uop::verify::lockstep_fw::{lockstep_image, SLOTS};
use crate::core::uop::verify::mutate::Mutant;
use crate::core::Core;
use crate::runner::pass::PassConfig;
use crate::runner::uop_pass::arm_uop_ranges;
use crate::runner::uop_pass::support::{CODE, POLL_TRIGGER};

/// `R3 = R1 + R2` (float add): the fast instruction of the synthetic pass.
const FADD: [u16; 3] = [0x013e, 0x0000, 0x1312];
/// `IF TRUE JUMP CODE`, the poll instruction.
const POLL: [u16; 3] = [0x063e, 0x0012, 0x0000];

/// A core that idles on the poll instruction after `n` float adds, in a random state, and its pass.
fn pass_core(n: usize, seed: u64) -> (Core, PassConfig) {
    let mut c = crate::core::support::core_with(&FADD.repeat(n));
    let poll = CODE + 3 * n as u32;
    for (k, p) in POLL.iter().enumerate() {
        c.dm_write(poll + k as u32, u32::from(*p)).unwrap();
    }
    c.preset_device(POLL_TRIGGER, 0);
    fill_state(&mut c, &mut Rng::new(seed), seed.is_multiple_of(2));
    c.pc = poll;
    let cfg = PassConfig {
        trigger: POLL_TRIGGER,
        idle_pc: poll,
        max_steps: 1_000,
        irq: None,
    };
    (c, cfg)
}

/// Two such cores, the second armed with the engine (and `m` planted when given).
fn armed_pair(n: usize, seed: u64, m: Option<Mutant>) -> (Core, Core, PassConfig) {
    let (a, cfg) = pass_core(n, seed);
    let (mut b, _) = pass_core(n, seed);
    arm_uop_ranges(
        &mut b,
        UopConfig::default(),
        cfg.idle_pc,
        &[(CODE, cfg.idle_pc + 3)],
    )
    .unwrap();
    if let Some(m) = m {
        plant(&mut b, m, 0).expect("a fast uop to plant in");
    }
    (a, b, cfg)
}

#[test]
fn the_synthetic_pass_runs_equal_in_lockstep_at_every_chunk_size_and_runs_fast() {
    for chunk in [1, 2, 3, 5, 64] {
        let (mut a, mut b, cfg) = armed_pair(12, 3, None);
        for _ in 0..3 {
            b.uop_begin_pass(cfg.idle_pc);
            let end = lockstep_pass(&mut a, &mut b, &cfg, chunk).unwrap();
            assert_eq!((end.steps, end.idle), (13, true), "chunk {chunk}");
        }
        let st = b.uop_stats();
        assert!(st.steps_uop > st.steps_interp_uop, "{chunk}: {st:?}");
    }
}

#[test]
fn a_wrong_handler_is_named_by_the_pass_lockstep() {
    // the classes a float add can reach: some state makes the add raise an exception and bail to
    // the interpreter (the wrapper changes nothing then), so a class is tried on 40 states
    for m in [
        Mutant::ResultBit,
        Mutant::Flag,
        Mutant::Stky,
        Mutant::AstatExtra,
    ] {
        let found = (0..40).find_map(|seed| {
            let (mut a, mut b, cfg) = armed_pair(6, seed, Some(m));
            b.uop_begin_pass(cfg.idle_pc);
            lockstep_pass(&mut a, &mut b, &cfg, 4).err()
        });
        let d = found.unwrap_or_else(|| panic!("{m:?} went unseen by the pass lockstep"));
        assert_eq!(d.field, m.field(), "{m:?} showed as {}", d.field);
    }
}

/// The directory of the local images, or the reason the test skips.
fn firmware() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os(FIRMWARE_ENV).map(std::path::PathBuf::from);
    if dir.is_none() {
        eprintln!("skipped: {FIRMWARE_ENV} is not set (local firmware images, never in git)");
    }
    dir
}

#[test]
fn the_real_org_and_pno_core2_passes_equal_the_interpreter_in_lockstep() {
    if firmware().is_none() {
        // the entry point reports it instead of failing
        assert!(matches!(firmware_lockstep(64), Ok(Outcome::Skipped(_))));
        return;
    }
    match firmware_lockstep(97) {
        Ok(Outcome::Done(c)) => {
            eprintln!("firmware lockstep: {c:?}");
            assert_eq!(c.passes, 8, "{c:?}");
            // 4 passes of about 6,000 steps per slot in chunks of 97
            assert!(c.compares >= 8 * 20 && c.steps >= 8 * 2_000, "{c:?}");
            // the engine ran the firmware, not the interpreter (ORG Core2: 5,584 of 5,953 steps)
            assert!(c.fast_steps * 2 > c.steps, "{c:?}");
        }
        Ok(Outcome::Skipped(why)) => eprintln!("skipped: {why}"),
        Err(f) => panic!("firmware lockstep: {f}"),
    }
}

#[test]
fn the_real_passes_hold_for_other_chunk_sizes_and_short_blocks() {
    let Some(dir) = firmware() else { return };
    for slot in &SLOTS {
        let Ok(image) = std::fs::read(dir.join(slot.file)) else {
            eprintln!("skipped: {} is not readable", slot.file);
            return;
        };
        for (chunk, max_block_steps) in [(1_000, 64), (31, 3), (7, 5)] {
            let cfg = UopConfig {
                max_block_steps,
                ..UopConfig::default()
            };
            let c = lockstep_image(&image, slot, chunk, cfg, |_| {})
                .unwrap_or_else(|f| panic!("chunk {chunk}, blocks of {max_block_steps}: {f}"));
            assert!(c.fast_steps > 0, "{}: {c:?}", slot.name);
        }
    }
}

#[test]
fn a_wrong_handler_in_the_real_engine_core_is_found_by_the_firmware_lockstep() {
    let Some(dir) = firmware() else { return };
    for slot in &SLOTS {
        let Ok(image) = std::fs::read(dir.join(slot.file)) else {
            eprintln!("skipped: {} is not readable", slot.file);
            return;
        };
        for m in [Mutant::ResultBit, Mutant::SramWord, Mutant::Stky] {
            let r = lockstep_image(&image, slot, 97, UopConfig::default(), |c| {
                plant(c, m, 0).expect("a fast uop in the firmware blocks");
            });
            assert!(
                matches!(r, Err(Failure::Diff { .. })),
                "{} / {m:?} went unseen: {r:?}",
                slot.name
            );
        }
    }
}
