//! Firmware-gated golden tests. Without `NS4_LLE_DIR` each prints `SKIPPED: ...` and returns (D20,
//! D128: the images are local only). The line goes straight to the stderr handle, so it shows
//! without `--nocapture`; with `NS4_LLE_GOLDEN_REQUIRE=1` every skip is a failure instead (a
//! golden test that ran nothing proves nothing). `NS4_LLE_DIR` set but unusable always fails: the
//! owner asked for the real images and did not get them. With the images:
//!
//! * `the_pinned_digests_match...` compares every runnable scenario with the pin file and FAILS on
//!   a mismatch. A missing pin file or entry is a skip with the command to make it, a failure
//!   under `NS4_LLE_GOLDEN_REQUIRE=1`;
//! * `every_tier_and_bus_equals...` needs no pin: it demands that every combination equals the
//!   baseline run of the same process, and prints which combinations ran and which were skipped.
//!
//! The engine tier rows cost one full engine run each, and `tier_arm_tests` already compares every
//! tier on the real boot, so they run for `fx-chain` only (the scenario with every chip and
//! three keys); the other scenarios run the bus replay rows.
//!
//! `NS4_LLE_TICKS` sets the run length (default `cli::DEFAULT_TICKS`), `NS4_LLE_THREADS` the
//! highest thread count of the bus rows (default `cli::DEFAULT_THREADS`).

use super::cli::{DEFAULT_THREADS, DEFAULT_TICKS};
use super::fw::{dir_from_env, parse_panel, parse_smp_pace, FirmwareWorld, DIR_ENV};
use super::matrix::run_matrix_rows;
use super::pin::{default_path, diff, key, Pins};
use super::run::run_engine;
use super::scenario::SCENARIOS;
use crate::tiers::EngineTiers;
use std::io::Write as _;
use std::path::PathBuf;

/// `NS4_LLE_GOLDEN_REQUIRE=1`: a skip is a failure.
fn require() -> bool {
    std::env::var_os("NS4_LLE_GOLDEN_REQUIRE").is_some_and(|v| v == "1")
}

/// Reports a skip where a run without `--nocapture` still shows it (`eprintln!` is captured, a
/// write to the stderr handle is not), or fails under [`require`].
fn skip(why: &str) {
    assert!(
        !require(),
        "NS4_LLE_GOLDEN_REQUIRE=1 but the test would be skipped: {why}"
    );
    let _ = writeln!(std::io::stderr(), "SKIPPED: {why}");
}

#[test]
fn the_smp_pace_value_is_at_comma_n_and_anything_else_is_off() {
    assert_eq!(parse_smp_pace("200,1"), Some((200, 1)));
    assert_eq!(parse_smp_pace(" 150 , 4 "), Some((150, 4)));
    assert_eq!(parse_smp_pace("200"), None);
    assert_eq!(parse_smp_pace("a,1"), None);
}

#[test]
fn panel_turns_parse_as_tick_id_delta_and_malformed_entries_are_skipped() {
    use nord_core::lle_io::{LleEvent, PanelEvent};
    let v = parse_panel("400,6,1; 520,7,-2;x,1,1;9,6");
    assert_eq!(v.len(), 2);
    assert_eq!(
        v[1],
        (
            520,
            LleEvent::Panel(PanelEvent::Encoder {
                index: 7,
                delta: -2
            })
        )
    );
    assert!(parse_panel("").is_empty());
}

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn world() -> Option<FirmwareWorld> {
    world_from(dir_from_env())
}

/// `None` (a skip) only when no directory is named; a named directory that cannot be opened is a
/// failure, not a skip.
fn world_from(dir: Option<PathBuf>) -> Option<FirmwareWorld> {
    let Some(dir) = dir else {
        skip("NS4_LLE_DIR is not set (no firmware images), golden digests not checked");
        return None;
    };
    match FirmwareWorld::open(&dir) {
        Ok(w) => Some(w),
        Err(e) => panic!("{DIR_ENV} is set but unusable: {e}"),
    }
}

#[test]
fn the_pinned_digests_match_the_baseline_engine_when_the_images_are_present() {
    let Some(w) = world() else { return };
    let ticks = env_num("NS4_LLE_TICKS", DEFAULT_TICKS);
    let path = default_path();
    let require = require();
    let pins = match Pins::load(&path) {
        Ok(Some(p)) => p,
        Ok(None) => {
            skip(&format!(
                "no pin file at {}; make it with: cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --ticks {ticks} --write",
                path.display()
            ));
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let mut bad = Vec::new();
    for sc in SCENARIOS.iter().filter(|s| s.pending.is_none()) {
        let got =
            run_engine(&w, sc, ticks, EngineTiers::BASELINE).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            got.pin.streams.values().all(|d| d.finite()),
            "{}: non-finite output: {:?}",
            sc.name,
            got.pin.streams
        );
        match pins.0.get(&key(sc.name, ticks)) {
            Some(want) => bad.extend(
                diff(want, &got.pin)
                    .into_iter()
                    .map(|d| format!("{}: {d}", sc.name)),
            ),
            None if require => bad.push(format!("{}: no pin for {} ticks", sc.name, ticks)),
            None => skip(&format!(
                "{}: no pin for {ticks} ticks (run lle_golden --write)",
                sc.name
            )),
        }
    }
    assert!(
        bad.is_empty(),
        "golden digests differ from {}:\n{}",
        path.display(),
        bad.join("\n")
    );
}

#[test]
fn every_tier_and_bus_equals_the_baseline_when_the_images_are_present() {
    let Some(w) = world() else { return };
    let ticks = env_num("NS4_LLE_TICKS", DEFAULT_TICKS);
    let threads = env_num("NS4_LLE_THREADS", DEFAULT_THREADS as u64) as usize;
    let mut failed = Vec::new();
    for sc in SCENARIOS.iter().filter(|s| s.pending.is_none()) {
        let rep = run_matrix_rows(&w, sc, ticks, threads, sc.name == "fx-chain");
        eprintln!("{}", rep.render());
        if !rep.ok() {
            failed.push(sc.name);
        }
    }
    assert!(
        failed.is_empty(),
        "scenarios whose combinations differ: {failed:?}"
    );
}

#[test]
fn a_named_but_unusable_image_directory_fails_instead_of_skipping() {
    let nowhere = std::env::temp_dir().join("nord_lle_no_such_image_dir");
    let r = std::panic::catch_unwind(|| world_from(Some(nowhere)));
    let msg = *r
        .err()
        .expect("an unusable directory must panic")
        .downcast::<String>()
        .unwrap();
    assert!(msg.contains("NS4_LLE_DIR is set but unusable"), "{msg}");
}

#[test]
fn no_directory_named_is_a_visible_skip_and_a_failure_when_required() {
    // `world_from(None)` is what a machine without images sees: no world and a SKIPPED line,
    // or a failure under NS4_LLE_GOLDEN_REQUIRE=1 (the contract, not the environment, is tested)
    if require() {
        assert!(std::panic::catch_unwind(|| world_from(None)).is_err());
    } else {
        assert!(world_from(None).is_none());
    }
    assert_eq!(env_num("NS4_LLE_DOES_NOT_EXIST", 7), 7);
}
