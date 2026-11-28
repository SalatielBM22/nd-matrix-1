//! OWNER: perf/arm-sb-executor. Deterministic profile of the ARM0 superblock executor on a real
//! boot slice (counters only, never a time; D20, D128: the firmware is the user's own image).
//!
//!     cargo run --release -p nord-tools --features sb-prof --bin arm-sb-prof -- \
//!         <bank0_CODE.bin> <bank0_SRAM.bin> <eeprom_image_256k.bin> [--tier t1|sb] [--check]
//!
//! Boots the image (as `arm-sb-bench`), runs the first phases of its plan on the idle-skipping
//! tier-1 path, sends the eight-key chord, then runs a window of whole ticks flat out through
//! `Machine::run` (`--tier t1`) or the superblock driver `run_sb_full` (`--tier sb`). The report
//! gives the dispatch count by uop kind (needs `--features sb-prof`), trace length histograms,
//! the exit mix and the tier coverage; the last line is the state digest. `--check` runs both
//! tiers from the same boot and exits 1 unless state hash, message digest and instruction count
//! agree. For host instructions, run under `valgrind --tool=callgrind
//! --toggle-collect=*measured_window*` (see `docs/specs/arm0-superblocks.md`, section 13).
//! With the file names `-` `-` `-` the synthetic loop machine of `run.rs` is used (no firmware).

#[path = "arm_sb_prof/args.rs"]
mod args;
#[path = "arm_sb_prof/report.rs"]
mod report;
#[path = "arm_sb_prof/run.rs"]
mod run;

use args::{parse_args, Args, Tier};
use nord_arm::machine::Machine;
use run::{boot, prelude, sb_state, window, Observed};

/// The booted (or synthetic) machine at the start of the window.
fn start(a: &Args) -> Result<Machine, String> {
    if a.code.as_os_str() == "-" {
        return Ok(run::synthetic());
    }
    let read = |p: &std::path::Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut m = boot(&read(&a.code)?, &read(&a.sram)?, &read(&a.eeprom)?)?;
    prelude(&mut m, a.prelude_scale, a.tick_insns)?;
    Ok(m)
}

fn one(a: &Args, m: &Machine, tier: Tier) -> Result<(Observed, String), String> {
    let (mut m, mut sb) = (m.clone(), sb_state(a.hot));
    let seen = window(&mut m, &mut sb, tier, a.warm, a.ticks, a.tick_insns)?;
    let kinds = nord_arm::machine::sb::exec::prof::take();
    let words = nord_arm::machine::sb::exec::prof::take_words();
    let pairs = nord_arm::machine::sb::exec::prof::take_pairs();
    let text = report::render(&sb, &kinds, &words, &pairs, seen.insns);
    Ok((seen, text))
}

fn main() {
    let a = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let fail = |e: String| -> ! {
        eprintln!("arm-sb-prof: {e}");
        std::process::exit(3)
    };
    let m = start(&a).unwrap_or_else(|e| fail(e));
    let (seen, text) = one(&a, &m, a.tier).unwrap_or_else(|e| fail(e));
    print!("{text}");
    println!(
        "digest tier {:?} state {:016x} messages {:016x} insns {}",
        a.tier, seen.state, seen.messages, seen.insns
    );
    if a.check {
        let other = if a.tier == Tier::Sb {
            Tier::T1
        } else {
            Tier::Sb
        };
        let (o, _) = one(&a, &m, other).unwrap_or_else(|e| fail(e));
        if o != seen {
            eprintln!("arm-sb-prof: tiers differ: {seen:?} against {o:?}");
            std::process::exit(1);
        }
        println!("check: both tiers agree");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_synthetic_machine_runs_both_tiers_to_one_state() {
        let a = parse_args(
            [
                "-",
                "-",
                "-",
                "--ticks",
                "2",
                "--tick-insns",
                "3000",
                "--hot",
                "0",
            ]
            .map(String::from),
        )
        .unwrap();
        let m = start(&a).unwrap();
        let (sb, text) = one(&a, &m, Tier::Sb).unwrap();
        let (t1, _) = one(&a, &m, Tier::T1).unwrap();
        assert_eq!(sb, t1);
        assert!(text.contains("traces: enters"), "{text}");
    }

    #[test]
    fn a_missing_image_is_reported() {
        let a = parse_args(["/nonexistent/c", "s", "e"].map(String::from)).unwrap();
        assert!(start(&a).err().unwrap().contains("/nonexistent/c"));
    }
}
