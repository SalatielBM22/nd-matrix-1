//! Tests of the tier options of `lle_engine_run`: parsing, the self-check against the baseline and
//! the telemetry file.
use super::*;
use nord_lle::tiers::ArmTier;
use std::path::PathBuf;

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn tier_options_parse_and_a_native_tier_needs_its_feature() {
    let a = parse(&v(&[
        "--dir",
        "d",
        "--arm-tier",
        "sb",
        "--sharc-tier",
        "uop",
        "--warmup",
        "7",
        "--telemetry",
        "t.json",
        "--check-baseline",
    ]))
    .unwrap();
    assert_eq!(a.tier.tiers.to_string(), "arm=sb sharc=uop");
    assert_eq!((a.tier.warmup, a.tier.check_baseline), (7, true));
    assert_eq!(a.tier.telemetry, Some(PathBuf::from("t.json")));
    assert_eq!(
        parse(&v(&["--dir", "d"])).unwrap().tier.tiers,
        EngineTiers::default()
    );
    assert!(parse(&v(&["--dir", "d", "--arm-tier", "jit"])).is_err());
    assert!(parse(&v(&["--dir", "d", "--warmup", "x"])).is_err());
    let native = EngineTiers {
        arm: ArmTier::Native,
        ..EngineTiers::default()
    };
    assert_eq!(
        parse(&v(&["--dir", "d", "--arm-tier", "sb-native"])).is_ok(),
        native.check().is_ok()
    );
}

#[test]
fn a_tiered_run_checks_itself_against_the_baseline_and_writes_the_telemetry() {
    let dir = std::env::temp_dir().join(format!("lle_engine_run_t_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (d, js) = (
        dir.to_string_lossy().into_owned(),
        dir.join("t.json").to_string_lossy().into_owned(),
    );
    let t = run(&v(&[
        "--dir",
        &d,
        "--no-arm",
        "--ticks",
        "40",
        "--runs",
        "2",
        "--arm-tier",
        "sb",
        "--sharc-tier",
        "uop",
        "--check-baseline",
        "--telemetry",
        &js,
        "--warmup",
        "5",
    ]));
    let json = std::fs::read_to_string(&js);
    let _ = std::fs::remove_dir_all(&dir);
    let t = t.unwrap();
    // --no-arm: no ARM0 to tier, and an empty directory has no DSP nodes: the run says both
    assert!(t.contains("tiers: arm=baseline sharc=uop"), "{t}");
    assert!(
        t.contains("--no-arm, so --arm-tier sb is not applied"),
        "{t}"
    );
    assert!(
        t.contains("tier check vs baseline (arm=baseline sharc=uop): IDENTICAL")
            && t.contains("nothing ran on a fast tier"),
        "{t}"
    );
    let j: serde_json::Value = serde_json::from_str(&json.unwrap()).unwrap();
    assert_eq!(
        (j["schema"].as_u64(), j["ticks"].as_u64()),
        (Some(2), Some(40))
    );
    assert_eq!(
        j["arm_tick_ns"]["n"].as_u64(),
        Some(35),
        "the 5 warm-up ticks are not timed"
    );
}

#[test]
fn the_baseline_has_nothing_to_compare_with_itself() {
    let dir = std::env::temp_dir().join(format!("lle_engine_run_b_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.to_string_lossy().into_owned();
    let t = run(&v(&[
        "--dir",
        &d,
        "--no-arm",
        "--ticks",
        "5",
        "--check-baseline",
    ]));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(t.unwrap().contains("nothing to compare"));
}
