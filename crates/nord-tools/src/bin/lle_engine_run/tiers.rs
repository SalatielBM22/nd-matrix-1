//! Tier options and the tier report of `lle_engine_run`: the text lines of a run and the JSON file
//! (`--telemetry`) the gate tool reads. Schema 2, counts and nanoseconds only (schema 1 had a
//! `truncated` flag per timing series, gone with the sample vector, and no `native_active`; nothing
//! read schema 1).
//!
//! ```text
//! {"schema":2,"tiers":{"arm":s,"sharc":s},"digest":"16 hex","ticks":n,
//!  "arm_tick_ns":{n,p50,p99,max,total},
//!  "arm":null|{tier,native_active,built,enters,guest_in_traces,guest_in_tier1,guest_generic,
//!              flushes,dropped,shadow_mismatches,idle:{probes,skips,skipped,executed,probe_executed,wfi}},
//!  "nodes":[{name,requested,effective,native_active,pass_ns:{..},uop:{passes,steps_uop,steps_interp_uop,
//!            steps_core_step,steps_native,translations,smc,maintain_calls}}]}
//! ```

use nord_lle::arm::ArmTierStats;
use nord_lle::telemetry::{StepSplit, Summary, TierReport};
use nord_lle::tiers::{ArmTier, EngineTiers, SharcTier};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::path::PathBuf;

/// The tier options of the command line.
#[derive(Default)]
pub struct TierOpts {
    pub tiers: EngineTiers,
    /// Ticks excluded from the timing percentiles.
    pub warmup: u64,
    /// Where to write the JSON report.
    pub telemetry: Option<PathBuf>,
    /// One more run on the baseline tiers, compared with the first.
    pub check_baseline: bool,
}

impl TierOpts {
    /// Takes `flag` if it is a tier option (`value` yields its value): `Ok(false)` for any other.
    pub fn flag(
        &mut self,
        flag: &str,
        value: &mut dyn FnMut() -> Result<String, String>,
    ) -> Result<bool, String> {
        match flag {
            "--arm-tier" => self.tiers.arm = value()?.parse::<ArmTier>()?,
            "--sharc-tier" => self.tiers.sharc = value()?.parse::<SharcTier>()?,
            "--warmup" => self.warmup = value()?.parse().map_err(|e| format!("--warmup: {e}"))?,
            "--telemetry" => self.telemetry = Some(value()?.into()),
            "--check-baseline" => self.check_baseline = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `Err` when this build lacks a tier that was asked for.
    pub fn check(&self) -> Result<(), String> {
        self.tiers.check()
    }

    /// The tiers a run applies: with `--no-arm` there is no ARM0 to put on a tier, so the ARM
    /// side stays at the baseline whatever was asked.
    pub fn applied(&self, tiers: EngineTiers, no_arm: bool) -> EngineTiers {
        EngineTiers {
            arm: if no_arm { ArmTier::Baseline } else { tiers.arm },
            ..tiers
        }
    }

    /// The line a run prints when part of the request does not apply.
    pub fn ignored_note(&self, no_arm: bool) -> Option<String> {
        (no_arm && self.tiers.arm != ArmTier::Baseline).then(|| {
            format!(
                "note: --no-arm, so --arm-tier {} is not applied (no ARM0 runs)",
                self.tiers.arm.name()
            )
        })
    }
}

/// What really ran on a fast tier in a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    /// The ARM host has a tier (a real `Arm0`, not the scripted double).
    pub arm: bool,
    /// DSP nodes that ran on the uop engine.
    pub nodes: usize,
}

impl Ran {
    pub fn of(r: &TierReport) -> Self {
        Self {
            arm: r.arm.as_ref().is_some_and(|a| a.tier != ArmTier::Baseline),
            nodes: r.nodes_on(SharcTier::Uop) + r.nodes_on(SharcTier::Native),
        }
    }
}

/// The line of `--check-baseline`: an error unless digest and host buffer are identical. When
/// nothing ran on a fast tier the comparison cannot show anything and the line says so.
pub fn verdict(
    tiers: EngineTiers,
    ran: Ran,
    (digest, base): (u64, u64),
    same_host: bool,
) -> Result<String, String> {
    if digest != base || !same_host {
        return Err(format!(
            "tier check vs baseline ({tiers}): DIFFERENT digest {digest:016x} vs {base:016x}, host buffer equal: {same_host}"
        ));
    }
    let what = if ran == Ran::default() {
        "nothing ran on a fast tier, so this shows nothing about them".to_string()
    } else {
        format!(
            "ARM tier {}, {} DSP node(s) on the uop engine",
            if ran.arm { "on" } else { "none" },
            ran.nodes
        )
    };
    Ok(format!(
        "tier check vs baseline ({tiers}): IDENTICAL digest {digest:016x} and host buffer ({what})"
    ))
}

fn us(ns: u64) -> f64 {
    ns as f64 / 1e3
}

fn summary_json(s: &Summary) -> Value {
    json!({"n": s.n, "p50": s.p50, "p99": s.p99, "max": s.max, "total": s.total})
}

fn split_json(s: &StepSplit) -> Value {
    json!({
        "passes": s.passes, "steps_uop": s.steps_uop, "steps_interp_uop": s.steps_interp_uop,
        "steps_core_step": s.steps_core_step, "steps_native": s.steps_native,
        "translations": s.translations, "smc": s.smc, "maintain_calls": s.maintain_calls,
    })
}

fn arm_json(a: &ArmTierStats) -> Value {
    json!({
        "tier": a.tier.name(), "native_active": a.native_active, "built": a.built,
        "enters": a.enters, "guest_in_traces": a.guest_in_traces,
        "guest_in_tier1": a.guest_in_tier1, "guest_generic": a.guest_generic,
        "flushes": a.flushes, "dropped": a.dropped, "shadow_mismatches": a.shadow_mismatches,
        "idle": {
            "probes": a.idle.probes, "skips": a.idle.skips, "skipped": a.idle.skipped,
            "executed": a.idle.executed, "probe_executed": a.idle.probe_executed, "wfi": a.idle.wfi,
        },
    })
}

/// The JSON document of one run (see the module docs).
pub fn report_json(r: &TierReport, digest: u64, ticks: u64) -> Value {
    json!({
        "schema": 2,
        "tiers": {"arm": r.tiers.arm.name(), "sharc": r.tiers.sharc.name()},
        "digest": format!("{digest:016x}"),
        "ticks": ticks,
        "arm_tick_ns": summary_json(&r.arm_tick),
        "arm": r.arm.as_ref().map(arm_json),
        "nodes": r.nodes.iter().map(|n| json!({
            "name": n.name,
            "requested": n.requested.name(),
            "effective": n.effective.name(),
            "native_active": n.native_active,
            "pass_ns": summary_json(&n.pass),
            "uop": split_json(&n.uop),
        })).collect::<Vec<_>>(),
    })
}

/// The report as text lines (microseconds).
pub fn report_text(r: &TierReport) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "tiers: {}", r.tiers);
    let a = &r.arm_tick;
    let _ = writeln!(
        o,
        "ARM tick: n {} p50 {:.1} us p99 {:.1} us max {:.1} us (p50 and p99 are bucket upper bounds, within 6.25 %)",
        a.n,
        us(a.p50),
        us(a.p99),
        us(a.max)
    );
    if let Some(s) = &r.arm {
        let _ = writeln!(
            o,
            "ARM tier {}: native {}, traces built {}, entered {}, guest insns in traces {} / tier 1 {} / generic {}, flushes {}, idle skips {} ({} insns), mismatches {}",
            s.tier.name(), s.native_active, s.built, s.enters, s.guest_in_traces,
            s.guest_in_tier1, s.guest_generic, s.flushes, s.idle.skips, s.idle.skipped,
            s.shadow_mismatches
        );
    }
    for n in &r.nodes {
        let p = &n.pass;
        let u = &n.uop;
        let _ = writeln!(
            o,
            "  {:<5} tier {} (asked {}, native blocks {}) pass p50 {:.1} us p99 {:.1} us max {:.1} us | uop steps {} interp-uop {} core-step {} native {} | translations {} smc {} maintain {}",
            n.name, n.effective.name(), n.requested.name(), n.native_active, us(p.p50), us(p.p99), us(p.max),
            u.steps_uop, u.steps_interp_uop, u.steps_core_step, u.steps_native,
            u.translations, u.smc, u.maintain_calls
        );
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_lle::telemetry::NodeTierReport;

    fn report() -> TierReport {
        TierReport {
            tiers: EngineTiers {
                arm: ArmTier::Superblock,
                sharc: SharcTier::Uop,
            },
            arm_tick: Summary {
                n: 4,
                p50: 2_000,
                p99: 9_000,
                max: 9_500,
                total: 14_000,
            },
            arm: Some(ArmTierStats {
                tier: ArmTier::Superblock,
                built: 3,
                enters: 40,
                ..ArmTierStats::default()
            }),
            nodes: vec![NodeTierReport {
                name: "pno1".into(),
                requested: SharcTier::Uop,
                effective: SharcTier::Uop,
                native_active: false,
                pass: Summary {
                    n: 8,
                    p50: 1_000,
                    p99: 5_000,
                    max: 6_000,
                    total: 12_000,
                },
                uop: StepSplit {
                    steps_uop: 90,
                    steps_core_step: 10,
                    ..StepSplit::default()
                },
            }],
        }
    }

    fn flag(o: &mut TierOpts, f: &str, v: &str) -> Result<bool, String> {
        let v = v.to_string();
        o.flag(f, &mut || Ok(v.clone()))
    }

    #[test]
    fn tier_flags_set_their_option_and_reject_unknown_names() {
        let mut o = TierOpts::default();
        assert_eq!(flag(&mut o, "--arm-tier", "sb"), Ok(true));
        assert_eq!(flag(&mut o, "--sharc-tier", "uop"), Ok(true));
        assert_eq!(flag(&mut o, "--warmup", "7"), Ok(true));
        assert_eq!(flag(&mut o, "--telemetry", "t.json"), Ok(true));
        assert_eq!(flag(&mut o, "--check-baseline", ""), Ok(true));
        assert_eq!(
            (o.tiers.arm, o.tiers.sharc),
            (ArmTier::Superblock, SharcTier::Uop)
        );
        assert_eq!((o.warmup, o.check_baseline), (7, true));
        assert_eq!(o.telemetry, Some(PathBuf::from("t.json")));
        assert_eq!(flag(&mut o, "--ticks", "5"), Ok(false));
        assert!(flag(&mut o, "--arm-tier", "jit").is_err());
        assert!(flag(&mut o, "--sharc-tier", "").is_err());
        assert!(flag(&mut o, "--warmup", "x").is_err());
        let mut missing = TierOpts::default();
        assert!(missing
            .flag("--warmup", &mut || Err("--warmup needs a value".into()))
            .is_err());
    }

    #[test]
    fn no_arm_means_no_arm_tier_and_the_run_says_so() {
        let o = TierOpts {
            tiers: EngineTiers {
                arm: ArmTier::Superblock,
                sharc: SharcTier::Uop,
            },
            ..TierOpts::default()
        };
        let applied = o.applied(o.tiers, true);
        assert_eq!(
            (applied.arm, applied.sharc),
            (ArmTier::Baseline, SharcTier::Uop)
        );
        assert_eq!(o.applied(o.tiers, false), o.tiers);
        assert!(o
            .ignored_note(true)
            .unwrap()
            .contains("--arm-tier sb is not applied"));
        assert_eq!(o.ignored_note(false), None);
        assert_eq!(TierOpts::default().ignored_note(true), None);
    }

    #[test]
    fn the_baseline_check_says_what_it_compared_and_fails_on_any_difference() {
        let t = EngineTiers {
            arm: ArmTier::Superblock,
            sharc: SharcTier::Uop,
        };
        let ok = verdict(
            t,
            Ran {
                arm: true,
                nodes: 3,
            },
            (0xAB, 0xAB),
            true,
        )
        .unwrap();
        assert!(
            ok.contains("IDENTICAL") && ok.contains("ARM tier on, 3 DSP node(s)"),
            "{ok}"
        );
        let vacuous = verdict(t, Ran::default(), (1, 1), true).unwrap();
        assert!(vacuous.contains("nothing ran on a fast tier"), "{vacuous}");
        let none = verdict(
            t,
            Ran {
                arm: false,
                nodes: 2,
            },
            (1, 1),
            true,
        )
        .unwrap();
        assert!(none.contains("ARM tier none, 2 DSP"), "{none}");
        assert!(verdict(t, Ran::default(), (1, 2), true)
            .unwrap_err()
            .contains("DIFFERENT"));
        assert!(verdict(t, Ran::default(), (1, 1), false)
            .unwrap_err()
            .contains("host buffer equal: false"));
    }

    #[test]
    fn ran_counts_what_really_ran_on_a_fast_tier() {
        let mut r = report();
        assert_eq!(
            Ran::of(&r),
            Ran {
                arm: true,
                nodes: 1
            }
        );
        r.arm = None;
        r.nodes[0].effective = SharcTier::Interp;
        assert_eq!(Ran::of(&r), Ran::default());
    }

    #[test]
    fn the_json_carries_the_schema_the_gate_tool_reads() {
        let v = report_json(&report(), 0xAB, 24);
        assert_eq!(v["schema"], 2);
        assert_eq!(v["tiers"]["arm"], "sb");
        assert_eq!(v["tiers"]["sharc"], "uop");
        assert_eq!(v["digest"], "00000000000000ab");
        assert_eq!(v["arm_tick_ns"]["p99"], 9_000);
        assert_eq!(v["arm"]["enters"], 40);
        assert_eq!(v["nodes"][0]["pass_ns"]["p50"], 1_000);
        assert_eq!(v["nodes"][0]["uop"]["steps_uop"], 90);
        assert_eq!(v["nodes"][0]["uop"]["steps_core_step"], 10);
        assert_eq!(v["nodes"][0]["effective"], "uop");
        let none = TierReport {
            arm: None,
            ..report()
        };
        assert!(report_json(&none, 0, 0)["arm"].is_null());
    }

    #[test]
    fn the_text_names_every_figure_in_microseconds() {
        let t = report_text(&report());
        assert!(t.contains("tiers: arm=sb sharc=uop"), "{t}");
        assert!(t.contains("p50 2.0 us p99 9.0 us max 9.5 us"), "{t}");
        assert!(t.contains("ARM tier sb:"), "{t}");
        assert!(
            t.contains("pno1") && t.contains("uop steps 90") && t.contains("core-step 10"),
            "{t}"
        );
    }
}
