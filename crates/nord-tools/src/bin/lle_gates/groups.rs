//! Which groups of contenders exist for the given files, and which parts cannot run and why. A
//! missing file is a skip (nothing to measure, exit 0); a file that cannot be read or a machine that
//! cannot boot is a failure (exit 3): a measurement that was asked for and did not happen is not a
//! clean run.

use crate::args::{Args, Only};
use crate::arm::{self, TIERS};
use crate::report::Kind;
use crate::sched::Contender;
use crate::sharc::{self, Source, ENGINES};
use nord_arm::machine::Machine;
use nord_sharc::runner::system::{pass_period_s, FRAME_RATE};
use nord_sharc::runner::uop_pass::RangeMode;
use nord_tools::arm_bench::boot;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The pass period in microseconds (2 frames at 43 402.34 Hz).
pub fn budget_us() -> f64 {
    pass_period_s(FRAME_RATE) * 1e6
}

/// A group of contenders measured together, and which pairs of its rows must agree exactly.
pub struct Group {
    pub name: String,
    pub kind: Kind,
    pub contenders: Vec<Contender>,
    /// `(reference, candidate)` row labels checked for exactness.
    pub pairs: Vec<(&'static str, &'static str)>,
}

/// A part that cannot run here because an input is not there.
pub struct Skip {
    pub part: String,
    pub why: String,
}

/// Everything `build` found.
#[derive(Default)]
pub struct Plan {
    pub groups: Vec<Group>,
    pub skips: Vec<Skip>,
    /// Parts that were asked for and could not be set up (unreadable file, boot failure).
    pub failures: Vec<Skip>,
}

fn show(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn missing(paths: &[&Path]) -> Option<String> {
    let gone: Vec<String> = paths
        .iter()
        .filter(|p| !p.is_file())
        .map(|p| p.display().to_string())
        .collect();
    (!gone.is_empty()).then(|| format!("missing {}", gone.join(", ")))
}

fn sharc_group(a: &Args, name: &str, source: Source, is_org: bool) -> Group {
    let ranges = RangeMode::named(&a.ranges).unwrap_or(RangeMode::Extent);
    Group {
        name: name.into(),
        kind: Kind::Sharc {
            budget_us: budget_us(),
            is_org,
        },
        contenders: a
            .engines
            .iter()
            .filter_map(|n| ENGINES.iter().find(|e| e.name == n))
            .map(|e| sharc::contender(source.clone(), *e, ranges, a.passes, a.warmup))
            .collect(),
        pairs: vec![
            ("interp", "aot"),
            ("interp", "uop"),
            ("interp", "uop-native"),
        ],
    }
}

/// One real SHARC core: its first existing image among `candidates`, its message script.
#[allow(clippy::too_many_arguments)]
fn core(
    a: &Args,
    plan: &mut Plan,
    name: &str,
    candidates: Vec<PathBuf>,
    preset: &str,
    msgs: &Option<PathBuf>,
    tag: &Option<String>,
    is_org: bool,
) {
    let Some(image) = candidates.iter().find(|p| p.is_file()) else {
        plan.skips.push(Skip {
            part: name.into(),
            why: format!("no image, looked for {}", show(&candidates)),
        });
        return;
    };
    if let Some(m) = msgs.as_ref().filter(|m| !m.is_file()) {
        plan.skips.push(Skip {
            part: name.into(),
            why: format!("missing message script {}", m.display()),
        });
        return;
    }
    let source = Source::Image {
        name: name.into(),
        image: image.display().to_string(),
        preset: preset.into(),
        msgs: msgs.as_ref().map(|m| m.display().to_string()),
        tag: tag.clone(),
    };
    plan.groups.push(sharc_group(a, name, source, is_org));
}

fn read(p: &Path) -> Result<Vec<u8>, String> {
    let v = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if v.is_empty() {
        return Err(format!("{}: empty file", p.display()));
    }
    Ok(v)
}

/// The ARM0 groups, one per budget, on one booted machine.
fn arm(a: &Args, plan: &mut Plan) {
    let [code, sram, ee] = a.arm_paths();
    if let Some(why) = missing(&[&code, &sram, &ee]) {
        plan.skips.push(Skip {
            part: "ARM0 tick loop".into(),
            why,
        });
        return;
    }
    let fail = |plan: &mut Plan, why: String| {
        plan.failures.push(Skip {
            part: "ARM0 tick loop".into(),
            why,
        })
    };
    let (c, s, e) = match (read(&code), read(&sram), read(&ee)) {
        (Ok(c), Ok(s), Ok(e)) => (c, s, e),
        (c, s, e) => {
            let why: Vec<String> = [c, s, e].into_iter().filter_map(|r| r.err()).collect();
            return fail(plan, why.join("; "));
        }
    };
    // `boot` asserts on a bad image or a boot that does not reach the main loop
    let booted = catch_unwind(AssertUnwindSafe(|| boot(&c, &s, &e)));
    let Ok(machine) = booted else {
        return fail(
            plan,
            "the ARM0 image did not boot to the main loop (see the panic above)".into(),
        );
    };
    let base: Rc<Machine> = Rc::new(machine);
    for budget in &a.budgets {
        plan.groups.push(Group {
            name: format!("ARM0 tick loop, {budget} insns per tick"),
            kind: Kind::Arm,
            contenders: a
                .tiers
                .iter()
                .filter_map(|n| TIERS.iter().find(|t| t.0 == n))
                .map(|(n, t)| arm::contender(base.clone(), n, *t, *budget, a.phase_scale))
                .collect(),
            pairs: vec![("noskip", "sb"), ("plain", "predecode")],
        });
    }
}

pub fn build(a: &Args) -> Plan {
    let mut plan = Plan::default();
    if a.only != Only::Arm {
        if a.synthetic {
            plan.groups.push(sharc_group(
                a,
                "synthetic poll core",
                Source::Synthetic,
                false,
            ));
        } else {
            core(
                a,
                &mut plan,
                "ORG Core2",
                a.org_candidates(),
                "org",
                &a.org_msgs,
                &a.aot_tag_org,
                true,
            );
            core(
                a,
                &mut plan,
                "PNO Core2",
                a.pno_candidates(),
                &a.pno_preset,
                &a.pno_msgs,
                &a.aot_tag_pno,
                false,
            );
        }
    }
    if a.only != Only::Sharc && !a.synthetic {
        arm(a, &mut plan);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{parse_args, tests::args};

    fn tmp(name: &str, bytes: &[u8]) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lle_gates_{name}_{}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn pno_core2_boots_with_the_org_preset_and_org_uses_its_own_message_script() {
        let img = tmp("img.bin", &[1, 2, 3, 4]);
        let msgs = tmp("msgs.txt", b"--msg 0:1=2");
        let a = parse_args(args(&[
            "--only",
            "sharc",
            "--org-image",
            img.to_str().unwrap(),
            "--pno-image",
            img.to_str().unwrap(),
            "--org-msgs",
            msgs.to_str().unwrap(),
            "--engines",
            "interp",
        ]))
        .unwrap();
        let plan = build(&a);
        assert_eq!(plan.groups.len(), 2, "{} skips", plan.skips.len());
        assert!(plan.skips.is_empty() && plan.failures.is_empty());
        assert_eq!(plan.groups[0].pairs[1], ("interp", "uop"));
        let _ = (std::fs::remove_file(&img), std::fs::remove_file(&msgs));
        // the preset and the script reach the source: the contenders carry them (see sharc.rs tests)
        assert_eq!(a.pno_preset, "org");
    }

    #[test]
    fn a_missing_image_or_script_is_a_skip_that_lists_where_it_looked() {
        let a = parse_args(args(&[
            "--only",
            "sharc",
            "--sram-dir",
            "/nonexistent/sram",
        ]))
        .unwrap();
        let plan = build(&a);
        assert!(plan.groups.is_empty() && plan.failures.is_empty());
        assert_eq!(plan.skips.len(), 2);
        let why = &plan.skips[0].why;
        assert!(
            why.contains("/nonexistent/sram") && why.contains("target/fw168/sram66"),
            "{why}"
        );
        let img = tmp("img2.bin", &[1]);
        let a = parse_args(args(&[
            "--only",
            "sharc",
            "--org-image",
            img.to_str().unwrap(),
            "--org-msgs",
            "/nonexistent/m.txt",
            "--pno-image",
            "/nonexistent/p.bin",
        ]))
        .unwrap();
        let plan = build(&a);
        let _ = std::fs::remove_file(&img);
        assert!(
            plan.skips[0].why.contains("missing message script"),
            "{}",
            plan.skips[0].why
        );
    }

    #[test]
    fn unreadable_arm_images_are_failures_and_absent_ones_are_skips() {
        let a = parse_args(args(&["--only", "arm", "--fw", "/nonexistent/fw"])).unwrap();
        let plan = build(&a);
        assert_eq!((plan.skips.len(), plan.failures.len()), (1, 0));
        assert!(plan.skips[0].why.contains("bank0_CODE.bin"));
        let dir = std::env::temp_dir().join(format!("lle_gates_fw_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["bank0_CODE.bin", "bank0_SRAM.bin", "eeprom_image_256k.bin"] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        let a = parse_args(args(&["--only", "arm", "--fw", dir.to_str().unwrap()])).unwrap();
        let plan = build(&a);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(plan.groups.is_empty() && plan.skips.is_empty());
        assert!(
            plan.failures[0].why.contains("empty file"),
            "{}",
            plan.failures[0].why
        );
    }

    #[test]
    fn the_synthetic_run_has_one_sharc_group_and_no_arm_part() {
        let a = parse_args(args(&["--synthetic"])).unwrap();
        let plan = build(&a);
        assert_eq!(plan.groups.len(), 1);
        assert!((budget_us() - 46.08).abs() < 0.01);
    }
}
