//! The run behind `lle-gates`: the plan of groups, the measurement of each, the exactness check,
//! the gates, and the text, JSON and counter file that come out.
//!
//! Exit codes: 0 report printed (or a clean skip: nothing to measure), 1 a gate FAILed (or, with
//! `--strict`, did not PASS), 3 a part failed, an engine disagreed with its reference or a row was
//! not steady (`EXACTNESS FAILED`: no gate is evaluated for that group), 4 timings refused for host
//! load. 2 (usage) is returned by `main`.

use crate::args::Args;
use crate::emit;
use crate::exact::{self, Exactness};
use crate::gates::{GateResult, Verdict};
use crate::groups::{budget_us, build, Group};
use crate::report::{self, any_runs, Row};
use crate::sched::{alternate, Meter};
use nord_sharc::runner::uop_report::UopReport;
use serde_json::{json, Value};

/// What the tool prints and how it exits.
pub struct Outcome {
    pub text: String,
    pub json: Value,
    /// `UopReport::list_json` of every counter set, for `python tools/uop_gates.py`.
    pub uop_reports: String,
    pub code: i32,
}

/// The counter sets of the last run of each row of a group.
fn counter_reports(group: &str, m: &crate::sched::Measured) -> Vec<UopReport> {
    m.series
        .iter()
        .filter_map(|s| {
            let mut r = s.runs.last()?.counters.clone()?;
            r.label = format!("{group} {}", s.label);
            Some(r)
        })
        .collect()
}

/// The exit code of a gate list: 1 when one FAILed (or, strict, one did not PASS), else 0.
fn gate_code(gates: &[GateResult], strict: bool) -> i32 {
    let bad = gates.iter().any(|g| match g.verdict {
        Verdict::Fail => true,
        Verdict::Pass => false,
        _ => strict,
    });
    i32::from(bad)
}

/// The more severe of two exit codes: 3 (failed) over 4 (refused) over 1 (gate FAIL) over 0.
pub fn worse(a: i32, b: i32) -> i32 {
    let rank = |c: i32| match c {
        3 => 3,
        4 => 2,
        1 => 1,
        _ => 0,
    };
    if rank(b) > rank(a) {
        b
    } else {
        a
    }
}

struct Measuring<'a> {
    a: &'a Args,
    meter: &'a Meter<'a>,
}

impl Measuring<'_> {
    /// One group: alternate, check exactness, evaluate gates. Returns its text, JSON, exit code.
    fn group(&self, g: &mut Group, reports: &mut Vec<UopReport>) -> (String, Value, i32, bool) {
        let a = self.a;
        let m = alternate(&mut g.contenders, a.runs, self.meter);
        let valid = m.load.valid(a.load_limit);
        let exact: Exactness = exact::check(&m, &g.pairs);
        let mut code = 0;
        let nothing = !any_runs(&m);
        if nothing || exact.failed() {
            code = 3;
        }
        let show = (valid || a.indicative) && !exact.failed();
        let rows: Vec<Row> = m
            .series
            .iter()
            .map(|s| report::row_of(s, g.kind, show))
            .collect();
        let mut notes = exact.notes.clone();
        if !valid && a.indicative {
            notes.push("INDICATIVE: host load above the limit, no gate verdict".into());
        }
        for s in m.series.iter().filter(|s| !s.timed && !s.runs.is_empty()) {
            notes.push(format!(
                "{} is an exactness run: counters only, no timing",
                s.label
            ));
        }
        let mut text = String::new();
        if exact.failed() {
            text += &format!(
                "== {} ==\nEXACTNESS FAILED: no timing is shown and no gate is evaluated\n",
                g.name
            );
            for f in &exact.failures {
                text += &format!("  - {f}\n");
            }
        } else if nothing {
            text += &format!(
                "== {} ==\nNOTHING MEASURED: no row produced a run\n",
                g.name
            );
        }
        text += &report::table(&g.name, g.kind, &rows, &notes);
        text += &emit::load_text(&m.load, a.load_limit);
        // the synthetic core is a wiring check: its 11-step pass says nothing about a gate
        let gates: Vec<GateResult> = if a.synthetic || exact.failed() || nothing {
            Vec::new()
        } else {
            report::gates_of(&g.name, g.kind, &rows, valid)
        };
        if a.synthetic {
            text += "  note: synthetic core: wiring check, no gate verdicts\n";
        }
        for r in &gates {
            text += &format!("  {}\n", r.line());
        }
        text.push('\n');
        code = worse(code, gate_code(&gates, a.strict));
        reports.extend(counter_reports(&g.name, &m));
        let json = json!({
            "name": g.name, "exactness_failed": exact.failed(),
            "exactness": {"failures": exact.failures, "notes": exact.notes},
            "rows": rows.iter().map(emit::row_json).collect::<Vec<_>>(),
            "load": emit::load_json(&m.load, a.load_limit),
            "gates": gates.iter().map(|r| json!({"gate": r.gate, "value": r.value, "limit": r.limit, "verdict": r.line()})).collect::<Vec<_>>(),
        });
        (text, json, code, valid)
    }
}

/// Everything: the plan, the early load refusal, the groups, the report.
pub fn run(a: &Args, meter: &Meter) -> Outcome {
    let mut plan = build(a);
    let mut text = String::new();
    let mut json = json!({"schema": 1, "tool": "lle-gates", "status": "ok"});
    let mut code = 0;
    for s in &plan.skips {
        text += &format!("SKIPPED {}: {}\n", s.part, s.why);
    }
    for s in &plan.failures {
        text += &format!("FAILED {}: {}\n", s.part, s.why);
        code = 3;
    }
    json["skipped"] = json!(plan
        .skips
        .iter()
        .map(|s| json!({"part": s.part, "why": s.why}))
        .collect::<Vec<_>>());
    json["failed"] = json!(plan
        .failures
        .iter()
        .map(|s| json!({"part": s.part, "why": s.why}))
        .collect::<Vec<_>>());
    if plan.groups.is_empty() {
        let status = if code == 3 { "failed" } else { "skipped" };
        json["status"] = json!(status);
        text += "nothing to measure (use --synthetic for the wiring check, see docs/research/lle-gates-howto.md)\n";
        return Outcome {
            text,
            json,
            uop_reports: "[]".into(),
            code,
        };
    }
    // refuse early: no point running minutes of passes on a loaded host
    let first = (meter.idle)();
    if !a.indicative && !crate::load::load_ok(first, a.load_limit) {
        text += &format!(
            "REFUSED: host background load {} is above the {:.0}% limit (or unknown); no timing was taken. \
             Close other work and run again, or pass --indicative for numbers marked as such.\n",
            first.map_or("unknown".into(), |l| format!("{l:.0}%")),
            a.load_limit
        );
        json["status"] = json!("refused");
        json["load"] = json!({"before": first, "limit_pct": a.load_limit});
        return Outcome {
            text,
            json,
            uop_reports: "[]".into(),
            code: worse(code, 4),
        };
    }
    let (mut groups_json, mut reports, mut all_valid) = (Vec::new(), Vec::new(), true);
    let run = Measuring { a, meter };
    for g in plan.groups.iter_mut() {
        let (t, j, c, valid) = run.group(g, &mut reports);
        (text, code, all_valid) = (text + &t, worse(code, c), all_valid && valid);
        groups_json.push(j);
    }
    if !all_valid && !a.indicative {
        json["status"] = json!("refused");
        text += "REFUSED: host load rose above the limit during the measurement; timings are withheld.\n";
        code = worse(code, 4);
    }
    json["params"] = json!({"runs": a.runs, "passes": a.passes, "warmup": a.warmup, "budgets": a.budgets, "budget_us": budget_us(), "bank": a.bank, "strict": a.strict});
    json["groups"] = json!(groups_json);
    Outcome {
        text,
        json,
        uop_reports: UopReport::list_json(&reports),
        code,
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod integration;

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(v: Verdict) -> GateResult {
        GateResult {
            gate: "g",
            value: String::new(),
            limit: String::new(),
            verdict: v,
        }
    }

    #[test]
    fn a_failed_gate_exits_one_and_only_strict_counts_the_others() {
        let pass = [gate(Verdict::Pass)];
        assert_eq!(gate_code(&pass, false), 0);
        assert_eq!(
            gate_code(&[gate(Verdict::Pass), gate(Verdict::Fail)], false),
            1
        );
        let soft = [
            gate(Verdict::Indicative),
            gate(Verdict::NotApplicable("x".into())),
        ];
        assert_eq!((gate_code(&soft, false), gate_code(&soft, true)), (0, 1));
        assert_eq!(gate_code(&[], true), 0, "no gates is not a failure");
    }

    #[test]
    fn the_more_severe_code_wins_failure_over_refusal_over_a_gate_fail() {
        assert_eq!(worse(0, 1), 1);
        assert_eq!(worse(1, 4), 4);
        assert_eq!(worse(4, 3), 3);
        assert_eq!(worse(3, 4), 3);
        assert_eq!(worse(3, 0), 3);
        assert_eq!(worse(0, 0), 0);
    }
}
