//! `lle-gates`: one reproducible measurement of the LLE engines against the gates of
//! `docs/research/sharc-compiler-design.md` section 12 and `docs/research/arm0-jit-design.md`
//! section 13. Usage and the measurement protocol: `docs/research/lle-gates-howto.md`.
//!
//! ```text
//! cargo run --release -p nord-tools --bin lle-gates -- [--fw target/fw_unpacked] [--bank 0]
//! cargo run --release -p nord-tools --bin lle-gates -- --synthetic     # no firmware: wiring check
//! cargo run --release -p nord-tools --features nord-sharc/uop-native --bin lle-gates -- ...  # native row
//! ```
//!
//! Per SHARC core (ORG Core2, PNO Core2) and per engine (interpreter, AOT, uop tier 1, uop checked,
//! uop native with the feature above) and per ARM0 tier and budget, the engines run one after the
//! other, round by round, after one discarded warm-up round. The report is a table and one JSON
//! object with mean, median, p99 and max per pass (or tick) as median [min..max] over the runs, the
//! steps per pass, the share of the 46.08 us budget, the G2 step split, `maintain_calls` and `smc`,
//! and for ARM the share of ticks under 1 ms. The host background load is sampled before the run,
//! before and during every run (system counters minus this process's own CPU time) and after it;
//! above 10 % the timings are withheld (exit 4) unless `--indicative` prints them marked. Two
//! engines whose medians differ by less than the larger min-max band are "within noise". Before any
//! verdict the engines are compared with their reference (steps and end state); a mismatch, a row
//! that is not steady or a run that broke is `EXACTNESS FAILED`.
//!
//! Firmware is read from the user's own directories (git-ignored `target/`, never committed); when
//! a needed file is missing the part is skipped with a message naming where it looked. Exit codes:
//! 0 report printed or skipped, 1 a gate FAILed (`--strict`: any gate not PASS), 2 usage, 3 a part
//! failed or exactness failed, 4 timings refused for host load.

// the statistics, load sampling, alternation, engines, gates and report behind the tool
#[path = "lle_gates/args.rs"]
mod args;
#[path = "lle_gates/arm.rs"]
mod arm;
#[path = "lle_gates/arm_sb.rs"]
mod arm_sb;
#[path = "lle_gates/emit.rs"]
mod emit;
#[path = "lle_gates/exact.rs"]
mod exact;
#[path = "lle_gates/gates.rs"]
mod gates;
#[path = "lle_gates/groups.rs"]
mod groups;
#[path = "lle_gates/load.rs"]
mod load;
#[path = "lle_gates/pygates.rs"]
mod pygates;
#[path = "lle_gates/report.rs"]
mod report;
#[path = "lle_gates/run.rs"]
mod run;
#[path = "lle_gates/sched.rs"]
mod sched;
#[path = "lle_gates/sharc.rs"]
mod sharc;
#[path = "lle_gates/stats.rs"]
mod stats;
// the booting and arming of one core, shared with `lle_sharc_bench` (not copied)
#[path = "lle_sharc_bench/job.rs"]
#[allow(dead_code)]
mod core_job;

/// Runs `tools/uop_gates.py` on the counter file, prints its verdict, keeps its status: 1 (a gate
/// failed) is a gate FAIL, any other non-zero status is a failure, and a script that could not run is
/// a failure only with `--strict` (the structural gates were then not evaluated).
fn structural_gates(out: &mut run::Outcome, args: &args::Args) {
    let Some(path) = &args.uop_reports else {
        return;
    };
    if let Err(e) = std::fs::write(path, &out.uop_reports) {
        eprintln!("lle-gates: {}: {e}", path.display());
        std::process::exit(3);
    }
    if out.uop_reports == "[]" {
        return;
    }
    let py = pygates::uop_gates(path);
    out.text += &format!(
        "== structural gates (tools/uop_gates.py {}) ==\n{}\n",
        path.display(),
        py.text
    );
    let code = match py.status {
        Some(0) => 0,
        Some(1) => 1,
        Some(_) => 3,
        None if args.strict => 3,
        None => 0,
    };
    out.json["structural_gates"] = serde_json::json!({"status": py.status, "text": py.text});
    out.code = run::worse(out.code, code);
}

fn main() {
    let args = match args::parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("lle-gates: {e}");
            std::process::exit(2);
        }
    };
    let window = std::time::Duration::from_millis(args.load_window_ms);
    let idle = || load::sample(window);
    let meter = sched::Meter {
        idle: &idle,
        begin: &load::mark,
        end: &load::load_since,
    };
    let mut out = run::run(&args, &meter);
    structural_gates(&mut out, &args);
    println!("{}", out.text);
    if let Some(path) = &args.json {
        if let Err(e) = std::fs::write(path, out.json.to_string()) {
            eprintln!("lle-gates: {}: {e}", path.display());
            std::process::exit(3);
        }
    }
    if out.code != 0 {
        std::process::exit(out.code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usage_text_names_every_option_the_parser_takes() {
        for opt in [
            "--fw",
            "--bank",
            "--synthetic",
            "--only",
            "--engines",
            "--tiers",
            "--runs",
            "--passes",
            "--warmup",
            "--tick-insns",
            "--phase-scale",
            "--org-image",
            "--pno-image",
            "--eeprom",
            "--aot-tag-org",
            "--aot-tag-pno",
            "--uop-ranges",
            "--load-limit",
            "--load-window-ms",
            "--indicative",
            "--json",
            "--uop-reports",
        ] {
            assert!(args::USAGE.contains(opt), "{opt}");
        }
    }

    #[test]
    fn the_synthetic_tool_run_exits_zero_and_prints_a_table() {
        let a = args::parse_args(
            [
                "--synthetic",
                "--runs",
                "1",
                "--passes",
                "10",
                "--engines",
                "uop",
            ]
            .map(String::from),
        )
        .unwrap();
        let meter = sched::Meter {
            idle: &|| Some(1.0),
            begin: &load::Mark::default,
            end: &|_| load::During::Pct(1.0),
        };
        let o = run::run(&a, &meter);
        assert_eq!(o.code, 0, "{}", o.text);
        assert!(o.text.contains("== synthetic poll core"));
    }
}
