//! Tier options and the tier report of `lle_engine_run`: the text lines of a run and the JSON file
//! (`--telemetry`) the gate tool reads. Schema 1, counts and nanoseconds only.
//!
//! ```text
//! {"schema":1,"tiers":{"arm":s,"sharc":s},"digest":"16 hex","ticks":n,
//!  "arm_tick_ns":{n,p50,p99,max,total,truncated},
//!  "arm":null|{tier,native_active,built,enters,guest_in_traces,guest_in_tier1,guest_generic,
//!              flushes,dropped,shadow_mismatches,idle:{probes,skips,skipped,executed,probe_executed,wfi}},
//!  "nodes":[{name,requested,effective,pass_ns:{..},uop:{passes,steps_uop,steps_interp_uop,
//!            steps_core_step,steps_native,translations,smc,maintain_calls}}]}
//! ```

use nord_lle::arm::ArmTierStats;
use nord_lle::telemetry::{StepSplit, Summary, TierReport};
use nord_lle::tiers::{ArmTier, EngineTiers, SharcTier};
use serde_json::{json, Value};
use std::fmt::Write as _;

/// `--arm-tier` / `--sharc-tier`: sets the tier named by the flag, `Ok(false)` for any other flag.
pub fn parse_tier_flag(flag: &str, value: &str, tiers: &mut EngineTiers) -> Result<bool, String> {
    match flag {
        "--arm-tier" => tiers.arm = value.parse::<ArmTier>()?,
        "--sharc-tier" => tiers.sharc = value.parse::<SharcTier>()?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn us(ns: u64) -> f64 {
    ns as f64 / 1e3
}

fn summary_json(s: &Summary) -> Value {
    json!({"n": s.n, "p50": s.p50, "p99": s.p99, "max": s.max, "total": s.total, "truncated": s.truncated})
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
        "schema": 1,
        "tiers": {"arm": r.tiers.arm.name(), "sharc": r.tiers.sharc.name()},
        "digest": format!("{digest:016x}"),
        "ticks": ticks,
        "arm_tick_ns": summary_json(&r.arm_tick),
        "arm": r.arm.as_ref().map(arm_json),
        "nodes": r.nodes.iter().map(|n| json!({
            "name": n.name,
            "requested": n.requested.name(),
            "effective": n.effective.name(),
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
        "ARM tick: n {} p50 {:.1} us p99 {:.1} us max {:.1} us{}",
        a.n,
        us(a.p50),
        us(a.p99),
        us(a.max),
        if a.truncated {
            " (percentiles of the first samples)"
        } else {
            ""
        }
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
            "  {:<5} tier {} (asked {}) pass p50 {:.1} us p99 {:.1} us max {:.1} us | uop steps {} interp-uop {} core-step {} native {} | translations {} smc {} maintain {}",
            n.name, n.effective.name(), n.requested.name(), us(p.p50), us(p.p99), us(p.max),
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
                truncated: false,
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
                pass: Summary {
                    n: 8,
                    p50: 1_000,
                    p99: 5_000,
                    max: 6_000,
                    total: 12_000,
                    truncated: false,
                },
                uop: StepSplit {
                    steps_uop: 90,
                    steps_core_step: 10,
                    ..StepSplit::default()
                },
            }],
        }
    }

    #[test]
    fn tier_flags_set_their_side_and_reject_unknown_names() {
        let mut t = EngineTiers::default();
        assert_eq!(parse_tier_flag("--arm-tier", "sb", &mut t), Ok(true));
        assert_eq!(parse_tier_flag("--sharc-tier", "uop", &mut t), Ok(true));
        assert_eq!((t.arm, t.sharc), (ArmTier::Superblock, SharcTier::Uop));
        assert_eq!(parse_tier_flag("--ticks", "5", &mut t), Ok(false));
        assert!(parse_tier_flag("--arm-tier", "jit", &mut t).is_err());
        assert!(parse_tier_flag("--sharc-tier", "", &mut t).is_err());
    }

    #[test]
    fn the_json_carries_the_schema_the_gate_tool_reads() {
        let v = report_json(&report(), 0xAB, 24);
        assert_eq!(v["schema"], 1);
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
