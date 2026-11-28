//! Runs of the whole tool on the synthetic core (no firmware): output, exit codes, load refusal.

use super::*;
use crate::args::{parse_args, tests::args};
use crate::load::{During, Mark};
use std::cell::Cell;

fn synthetic(extra: &[&str]) -> Args {
    let mut v = vec![
        "--synthetic",
        "--runs",
        "2",
        "--passes",
        "20",
        "--warmup",
        "2",
    ];
    v.extend_from_slice(extra);
    parse_args(args(&v)).unwrap()
}

/// Runs the tool with `idle` as the idle-window load and `during` as the load during a run.
fn go(a: &Args, idle: &dyn Fn() -> Option<f64>, during: During) -> Outcome {
    let end = move |_m: Mark| during;
    run(
        a,
        &Meter {
            idle,
            begin: &Mark::default,
            end: &end,
        },
    )
}

fn calm(a: &Args) -> Outcome {
    go(a, &|| Some(2.0), During::Pct(2.0))
}

#[test]
fn a_synthetic_smoke_run_prints_the_table_json_and_counters_without_firmware() {
    let o = calm(&synthetic(&["--engines", "interp,uop,uop-checked"]));
    assert_eq!(o.code, 0, "{}", o.text);
    assert!(
        o.text
            .contains("== synthetic poll core (budget 46.08 us/pass) =="),
        "{}",
        o.text
    );
    assert!(o.text.contains("timings valid"), "{}", o.text);
    assert!(
        o.text.contains("uop-checked is an exactness run"),
        "{}",
        o.text
    );
    assert!(
        o.text.contains("not a timing") && o.text.contains("no gate verdicts"),
        "{}",
        o.text
    );
    assert!(o.json["groups"][0]["gates"].as_array().unwrap().is_empty());
    let rows = o.json["groups"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[1]["timing"]["median_us"]["median"]
        .as_f64()
        .is_some_and(f64::is_finite));
    assert_eq!(
        rows[1]["steps_per_pass"], 11.0,
        "the 11-step pass, for every engine"
    );
    assert_eq!(
        rows[0]["steps_per_pass"], 11.0,
        "the interpreter row has it too"
    );
    assert_eq!(
        (
            &rows[1]["counters"]["maintain_calls"],
            &rows[1]["counters"]["smc"]
        ),
        (&json!(0), &json!(0))
    );
    assert!(
        rows[2]["timing"].is_null() && rows[2]["counters"]["replay_checked"].as_u64().unwrap() > 0
    );
    let v: Value = serde_json::from_str(&o.uop_reports).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 2, "uop and uop-checked");
    assert_eq!(v[0]["window"], "measured");
    assert!(v[0]["label"]
        .as_str()
        .unwrap()
        .starts_with("synthetic poll core"));
    assert_eq!(o.json["groups"][0]["exactness_failed"], false);
}

#[test]
fn interp_and_uop_agree_on_steps_and_end_state_so_the_exactness_check_is_clean() {
    let o = calm(&synthetic(&["--engines", "interp,uop"]));
    assert!(!o.text.contains("EXACTNESS FAILED"), "{}", o.text);
    assert_eq!(o.json["groups"][0]["exactness"]["failures"], json!([]));
}

#[test]
fn a_loaded_host_refuses_timings_before_measuring_anything() {
    let o = go(&synthetic(&[]), &|| Some(80.0), During::Pct(80.0));
    assert_eq!(o.code, 4);
    assert!(
        o.text.contains("REFUSED") && o.text.contains("80%"),
        "{}",
        o.text
    );
    assert_eq!(o.json["status"], "refused");
    assert!(o.json.get("groups").is_none(), "no group was measured");
    let unknown = go(&synthetic(&[]), &|| None, During::Unavailable);
    assert_eq!(unknown.code, 4, "an unknown load is not below the limit");
}

#[test]
fn load_that_rises_during_the_run_withholds_the_timings_after_the_fact() {
    let n = Cell::new(0u32);
    // calm at the start, busy from the fourth sample on
    let idle = || {
        n.set(n.get() + 1);
        Some(if n.get() < 4 { 2.0 } else { 70.0 })
    };
    let o = go(
        &synthetic(&["--engines", "interp,uop"]),
        &idle,
        During::Pct(2.0),
    );
    assert_eq!(o.code, 4, "{}", o.text);
    assert!(
        o.text.contains("withheld") && o.text.contains("TIMINGS NOT VALID"),
        "{}",
        o.text
    );
    assert!(o.json["groups"][0]["rows"][0]["timing"].is_null());
    assert!(
        o.json["groups"][0]["rows"][1]["counters"]["maintain_calls"].is_u64(),
        "counters stay"
    );
}

#[test]
fn load_by_others_during_a_run_alone_flags_the_run() {
    // the idle windows are quiet, the run itself saw 40 % used by other processes
    let o = go(
        &synthetic(&["--engines", "interp"]),
        &|| Some(1.0),
        During::Pct(40.0),
    );
    assert_eq!(o.code, 4, "{}", o.text);
    assert!(o.text.contains("TIMINGS NOT VALID"), "{}", o.text);
}

#[test]
fn indicative_prints_loaded_timings_marked_and_exits_zero() {
    let o = go(
        &synthetic(&["--engines", "uop", "--indicative"]),
        &|| Some(90.0),
        During::Pct(90.0),
    );
    assert_eq!(o.code, 0, "{}", o.text);
    assert!(
        o.text.contains("INDICATIVE") && o.text.contains("no gate verdict"),
        "{}",
        o.text
    );
    assert!(o.json["groups"][0]["rows"][0]["timing"]["median_us"].is_object());
    assert!(
        !o.text.contains("PASS") && !o.text.contains("FAIL"),
        "{}",
        o.text
    );
}

#[test]
fn missing_firmware_is_a_clean_skip_that_says_where_it_looked() {
    let a = parse_args(args(&[
        "--fw",
        "/nonexistent/lle-gates-fw",
        "--sram-dir",
        "/nonexistent/sram",
    ]))
    .unwrap();
    let o = calm(&a);
    assert_eq!(o.code, 0);
    assert_eq!(o.json["status"], "skipped");
    assert!(
        o.text
            .contains("SKIPPED ORG Core2: no image, looked for /nonexistent/sram"),
        "{}",
        o.text
    );
    assert!(
        o.text.contains("SKIPPED ARM0 tick loop") && o.text.contains("bank0_CODE.bin"),
        "{}",
        o.text
    );
    assert_eq!(o.json["skipped"].as_array().unwrap().len(), 3);
}

#[test]
fn when_every_engine_errors_the_exit_is_not_zero() {
    // only the native tier, which this build does not have: nothing was measured
    let o = calm(&synthetic(&["--engines", "aot"]));
    assert_eq!(o.code, 3, "{}", o.text);
    assert!(o.text.contains("NOTHING MEASURED"), "{}", o.text);
}

#[test]
fn a_run_that_does_not_return_to_its_poll_loop_is_exactness_failed_with_no_verdict() {
    use crate::groups::Group;
    use crate::report::Kind;
    use crate::sched::{Contender, Sample};
    let bad = Contender {
        label: "uop".into(),
        timed: true,
        run: Box::new(|| {
            Ok(Sample {
                us: vec![1.0],
                steps: vec![5],
                steady: false,
                fingerprint: Some(1),
                ..Sample::default()
            })
        }),
    };
    let good = Contender {
        label: "interp".into(),
        timed: true,
        run: Box::new(|| {
            Ok(Sample {
                us: vec![9.0],
                steps: vec![6],
                steady: true,
                fingerprint: Some(2),
                ..Sample::default()
            })
        }),
    };
    let mut g = Group {
        name: "ORG Core2".into(),
        kind: Kind::Sharc {
            budget_us: 46.08,
            is_org: true,
        },
        contenders: vec![good, bad],
        pairs: vec![("interp", "uop")],
    };
    let a = parse_args(args(&["--runs", "1"])).unwrap();
    let meter = Meter {
        idle: &|| Some(1.0),
        begin: &Mark::default,
        end: &|_| During::Pct(1.0),
    };
    let (text, json, code, _) = Measuring {
        a: &a,
        meter: &meter,
    }
    .group(&mut g, &mut Vec::new());
    assert_eq!(code, 3, "{text}");
    assert!(
        text.contains("EXACTNESS FAILED") && text.contains("did not end where it should"),
        "{text}"
    );
    assert!(
        text.contains("uop ran 5 steps where interp ran 6"),
        "{text}"
    );
    assert!(text.contains("different state than interp"), "{text}");
    assert!(
        !text.contains("PASS") && json["gates"].as_array().unwrap().is_empty(),
        "{text}"
    );
    assert!(
        json["rows"][0]["timing"].is_null(),
        "no timing is shown for an inexact group"
    );
}

#[test]
fn runs_too_short_for_the_counters_are_judged_by_the_idle_windows_alone() {
    let o = go(
        &synthetic(&["--engines", "interp,uop"]),
        &|| Some(1.0),
        During::TooShort,
    );
    assert_eq!(o.code, 0, "{}", o.text);
    assert!(o.text.contains("timings valid"), "{}", o.text);
}
