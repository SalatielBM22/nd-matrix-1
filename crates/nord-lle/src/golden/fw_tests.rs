//! Firmware-gated golden tests. Without `NS4_LLE_DIR` each prints `SKIPPED: ...` and returns (D20,
//! D128: the images are local only). With it:
//!
//! * `the_pinned_digests_match...` compares every runnable scenario with the pin file and FAILS on
//!   a mismatch. A missing pin file or entry is a skip with the command to make it, unless
//!   `NS4_LLE_GOLDEN_REQUIRE=1` (then it fails: a golden test with nothing pinned proves nothing);
//! * `every_tier_and_bus_equals...` needs no pin: it demands that every combination equals the
//!   baseline run of the same process, and prints which combinations ran and which were skipped.
//!
//! A skip is printed with `eprintln!`, which `cargo test` hides for a passing test: run with
//! `-- --nocapture` to see it. A directory that is set but unusable FAILS (a typo must not read as
//! a pass).
//!
//! The engine tier rows cost one full engine run each, and `tier_arm_tests` already compares every
//! tier on the real boot, so they run for `fx-chain` only (the scenario with every chip and
//! three keys); the other scenarios run the bus replay rows.
//!
//! `NS4_LLE_TICKS` sets the run length (default `cli::DEFAULT_TICKS`), `NS4_LLE_THREADS` the
//! highest thread count of the bus rows (default `cli::DEFAULT_THREADS`).

use super::cli::{DEFAULT_THREADS, DEFAULT_TICKS};
use super::fw::{dir_from_env, FirmwareWorld, DIR_ENV};
use super::matrix::run_matrix_rows;
use super::pin::{default_path, diff, key, Pins};
use super::run::run_engine;
use super::scenario::SCENARIOS;
use crate::tiers::EngineTiers;

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn world() -> Option<FirmwareWorld> {
    let Some(dir) = dir_from_env() else {
        eprintln!(
            "SKIPPED: NS4_LLE_DIR is not set (no firmware images), golden digests not checked"
        );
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
    let require = std::env::var_os("NS4_LLE_GOLDEN_REQUIRE").is_some_and(|v| v == "1");
    let pins = match Pins::load(&path) {
        Ok(Some(p)) => p,
        Ok(None) if !require => {
            eprintln!(
                "SKIPPED: no pin file at {}; make it with: cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --ticks {ticks} --write",
                path.display()
            );
            return;
        }
        Ok(None) => panic!(
            "NS4_LLE_GOLDEN_REQUIRE=1 and no pin file at {}",
            path.display()
        ),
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
            None => eprintln!(
                "SKIPPED {}: no pin for {ticks} ticks (run lle_golden --write)",
                sc.name
            ),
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
fn the_skip_message_is_what_a_machine_without_images_sees() {
    // Documents the contract: with the variable unset `world()` is `None` and nothing runs.
    if std::env::var_os("NS4_LLE_DIR").is_none() {
        assert!(world().is_none());
    }
    assert_eq!(env_num("NS4_LLE_DOES_NOT_EXIST", 7), 7);
}
