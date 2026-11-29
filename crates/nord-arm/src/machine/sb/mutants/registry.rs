//! OWNER: W3-VERIF. Registry-level proof of layer L5: the central registry
//! ([`super::MUTANTS`], [`super::BLOCKS`]) is complete, consistent with the owners' own tables and
//! every registered id is killed by a named suite.
//!
//! What is checked, and against what:
//!
//! * ids are unique, ascending, inside one block of [`super::BLOCKS`] (blocks are disjoint), and
//!   each has a one-line description;
//! * every site in the sources of `machine/sb/` (a call `mutant(<id>)`, `is_active(<id>)`,
//!   `pick(<id>,` or `m(<id>)`) is registered, and every registered id has a site (the sources are
//!   read from disk; the native sites count only with the `sb-native` feature);
//! * the registry equals the union of the tables the owners keep next to their sites;
//! * every id lies in the range of a named suite ([`SUITES`]), that suite exists in the sources,
//!   names the table it iterates, and (unless it is a native suite) passes when the test binary
//!   runs it by name. The suites replay each mutant of their table under `mutants::with(id, ..)`
//!   and assert that a check fails, so a passing suite is a kill of every id of its table. The
//!   native suites skip on a host where `native::available()` is false (only Windows x86_64 is a
//!   proven target) and take minutes in a debug build, so the registry names them and checks
//!   their text but leaves the run to their own tests, which CI runs on Windows.
//!
//! A mutant of the registry itself (an id dropped from a table, a suite that stops iterating its
//! table) is caught by the equality checks above, which `the_checks_notice_a_wrong_registry`
//! exercises on synthetic data.

use super::{block_of, BLOCKS, MUTANTS};
use crate::machine::sb::{exec, exec_alu, exec_flow, exec_mem, flagopt, fuse, lower_dp};
use crate::machine::sb::{loopshape, loopwatch, lower_flow, lower_mem, lower_mul, pred, run};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The ids of the cache and stale-trace sites (`650..=655`, W1-CACHE): the module keeps no table,
/// its suite lists them as literals (`stale/revalidate_tests.rs::mutants_are_killed`).
const CACHE_IDS: &[u32] = &[650, 651, 652, 653, 654, 655];

/// A named suite that kills the ids `lo..=hi`.
struct Suite {
    /// Test path below `machine::sb::`, run by name.
    test: &'static str,
    /// Source file of the suite below `machine/sb/`.
    file: &'static str,
    /// A name the file must mention: the table (or the literals) the suite iterates.
    marker: &'static str,
    lo: u32,
    hi: u32,
    /// Exists only with the `sb-native` feature.
    native: bool,
}

/// One suite per block of [`BLOCKS`] that has sites. Each iterates its owner's table and asserts
/// that the check it replays fails under every id.
const SUITES: &[Suite] = &[
    Suite {
        test: "lower_dp::classes::the_decision_model_kills_every_mutant_site",
        file: "lower_dp/classes.rs",
        marker: "MUTANT_SITES",
        lo: 0,
        hi: 99,
        native: false,
    },
    Suite {
        test: "lower_mem::semantics::every_mutant_of_this_package_is_killed_by_its_semantic_suite",
        file: "lower_mem/semantics.rs",
        marker: "MUTANTS",
        lo: 100,
        hi: 199,
        native: false,
    },
    Suite {
        test: "lower_flow::kills::every_flow_mutant_dies_in_the_cheap_suites",
        file: "lower_flow/kills.rs",
        marker: "FLOW_MUTANTS",
        lo: 200,
        hi: 299,
        native: false,
    },
    Suite {
        test: "exec_alu::kill::every_planted_mutant_is_killed_and_the_unmutated_suite_passes",
        file: "exec_alu/kill.rs",
        marker: "MUTANTS",
        lo: 300,
        hi: 349,
        native: false,
    },
    Suite {
        test: "exec_mem::fuzz::every_mutant_is_killed_by_the_differential_suite",
        file: "exec_mem/fuzz.rs",
        marker: "MUTANTS",
        lo: 350,
        hi: 399,
        native: false,
    },
    Suite {
        test: "exec::kills::every_executor_mutant_is_killed_by_a_suite_of_this_package",
        file: "exec/kills.rs",
        marker: "FLOW_MUTANTS",
        lo: 400,
        hi: 499,
        native: false,
    },
    Suite {
        test: "fuse::kills::every_peephole_mutant_is_killed_by_a_suite_of_this_package",
        file: "fuse/kills.rs",
        marker: "PRED_MUTANTS",
        lo: 500,
        hi: 599,
        native: false,
    },
    Suite {
        test: "run::mutant_tests::every_driver_mutant_is_killed_by_its_scenario",
        file: "run/mutant_tests.rs",
        marker: "MUTANTS",
        lo: 600,
        hi: 639,
        native: false,
    },
    Suite {
        test: "loopshape::kills::every_mutant_of_the_loop_package_is_killed_by_a_named_suite",
        file: "loopshape/kills.rs",
        marker: "MUTANTS",
        lo: 640,
        hi: 649,
        native: false,
    },
    Suite {
        test: "stale::revalidate_tests::mutants_are_killed",
        file: "stale/revalidate_tests.rs",
        marker: "655,",
        lo: 650,
        hi: 659,
        native: false,
    },
    Suite {
        test: "run::mutant_tests::every_driver_mutant_is_killed_by_its_scenario",
        file: "run/mutant_tests.rs",
        marker: "MUTANTS",
        lo: 660,
        hi: 669,
        native: false,
    },
    Suite {
        test: "exec_flow::fast::tests::fast_arms_kill_every_mutant",
        file: "exec_flow/fast.rs",
        marker: "FAST_MUTANTS",
        lo: 670,
        hi: 699,
        native: false,
    },
    Suite {
        test: "native::lower_dp::kill::every_native_dp_mutant_is_killed_by_the_differential_suite",
        file: "native/lower_dp/kill.rs",
        marker: "MUTANTS",
        lo: 800,
        hi: 849,
        native: true,
    },
    Suite {
        test: "native::lower_mem::kill::every_native_memory_and_flow_mutant_is_killed_and_the_baseline_passes",
        file: "native/lower_mem/kill.rs",
        marker: "MUTANTS",
        lo: 850,
        hi: 893,
        native: true,
    },
    Suite {
        test: "native::difftest::tests::every_w3_nint_mutant_is_killed",
        file: "native/difftest.rs",
        marker: "MUTANTS",
        lo: 894,
        hi: 899,
        native: true,
    },
    Suite {
        test: "lower_mul::diff::every_mutant_site_is_killed",
        file: "lower_mul/diff.rs",
        marker: "MUTANT_SITES",
        lo: 900,
        hi: 949,
        native: false,
    },
];

/// Whether ids of the native blocks (`800..=899`) are compiled in.
const fn native_on() -> bool {
    cfg!(feature = "sb-native")
}

/// The ids of every table the owners keep next to their sites.
fn owner_tables() -> BTreeSet<u32> {
    let mut ids: BTreeSet<u32> = CACHE_IDS.iter().copied().collect();
    let tables: &[&[(u32, &str)]] = &[
        lower_dp::MUTANT_SITES,
        lower_mem::MUTANTS,
        lower_flow::FLOW_MUTANTS,
        exec_alu::MUTANTS,
        exec_mem::MUTANTS,
        exec_flow::MUTANTS,
        exec_flow::fast::FAST_MUTANTS,
        exec::MUTANTS,
        flagopt::MUTANTS,
        fuse::MUTANTS,
        pred::MUTANTS,
        run::MUTANTS,
        loopshape::MUTANTS,
        loopwatch::MUTANTS,
        lower_mul::MUTANT_SITES,
    ];
    for t in tables {
        ids.extend(t.iter().map(|m| m.0));
    }
    #[cfg(feature = "sb-native")]
    {
        use crate::machine::sb::native::lower_mem as nmem;
        use crate::machine::sb::native::{difftest, lower_dp as ndp, lower_flow as nflow};
        for t in [
            ndp::MUTANTS,
            nmem::MUTANTS,
            nflow::MUTANTS,
            difftest::MUTANTS,
        ] {
            ids.extend(t.iter().map(|m| m.0));
        }
    }
    ids
}

/// The ids registered in [`MUTANTS`].
fn registered() -> BTreeSet<u32> {
    MUTANTS.iter().map(|m| m.0).collect()
}

/// The ids a source text consults: `mutant(<n>`, `is_active(<n>`, `pick(<n>` and `m(<n>`, on
/// lines that are not comments. A call of the same name with a variable argument is no site.
fn sites_in(src: &str) -> BTreeSet<u32> {
    let mut found = BTreeSet::new();
    for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
        for call in ["mutant(", "is_active(", "pick(", "m("] {
            let mut rest = line;
            while let Some(at) = rest.find(call) {
                let before = rest[..at].chars().next_back();
                let after = &rest[at + call.len()..];
                let digits: String = after
                    .trim_start()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                let word_start = !before.is_some_and(|c| c.is_alphanumeric() || c == '_');
                if word_start {
                    if let Ok(n) = digits.parse() {
                        found.insert(n);
                    }
                }
                rest = after;
            }
        }
    }
    found
}

/// Every `.rs` file below `dir`, except the registry's own (`mutants.rs`, `mutants/`).
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the sources are on disk") {
        let path = entry.expect("a directory entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if name != "mutants" {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") && name != "mutants.rs" {
            out.push(path);
        }
    }
}

fn sb_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/machine/sb")
}

fn read(file: &str) -> String {
    std::fs::read_to_string(sb_dir().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn the_blocks_are_well_formed_and_disjoint() {
    for &(owner, lo, hi) in BLOCKS {
        assert!(lo <= hi, "{owner}: empty block");
        assert_eq!(block_of(lo), Some(owner));
        assert_eq!(block_of(hi), Some(owner));
    }
    for (i, a) in BLOCKS.iter().enumerate() {
        for b in &BLOCKS[i + 1..] {
            assert!(a.2 < b.1 || b.2 < a.1, "{} overlaps {}", a.0, b.0);
        }
    }
    assert_eq!(block_of(1000), None);
}

#[test]
fn every_registered_id_is_unique_and_inside_a_block() {
    assert!(
        MUTANTS.windows(2).all(|w| w[0].0 < w[1].0),
        "ids are unique and ascending"
    );
    for &(id, what) in MUTANTS {
        assert!(block_of(id).is_some(), "mutant {id} is outside every block");
        assert!(
            !what.trim().is_empty() && !what.contains('\n'),
            "mutant {id} has no one-line description"
        );
        assert!(!what.contains('\u{2014}'), "mutant {id}: no em dash");
    }
    let per_block = |lo: u32, hi: u32| MUTANTS.iter().filter(|m| (lo..=hi).contains(&m.0)).count();
    assert!(per_block(0, 99) >= 11, "W1-DP: sites 0..=10");
    assert!(per_block(350, 399) >= 17, "W1-XMEM: sites 350..=366");
    assert!(per_block(900, 949) >= 8, "W2-MUL: sites 900..=907");
}

#[test]
fn every_site_in_the_sources_is_registered_and_every_registered_id_has_a_site() {
    let mut files = Vec::new();
    sources(&sb_dir(), &mut files);
    assert!(files.len() > 100, "the walk found the sources");
    let mut sites = BTreeSet::new();
    for f in &files {
        let src = std::fs::read_to_string(f).expect("a source file");
        sites.extend(sites_in(&src));
    }
    let wanted: BTreeSet<u32> = sites
        .iter()
        .copied()
        .filter(|id| native_on() || !(800..=899).contains(id))
        .collect();
    let reg = registered();
    let unregistered: Vec<_> = wanted.difference(&reg).collect();
    assert!(
        unregistered.is_empty(),
        "sites without an entry: {unregistered:?}"
    );
    let siteless: Vec<_> = reg.difference(&sites).collect();
    assert!(siteless.is_empty(), "entries without a site: {siteless:?}");
}

#[test]
fn the_registry_equals_the_tables_of_the_owners() {
    let tables = owner_tables();
    let reg = registered();
    let missing: Vec<_> = tables.difference(&reg).collect();
    let extra: Vec<_> = reg.difference(&tables).collect();
    assert!(
        missing.is_empty(),
        "in an owner table, not registered: {missing:?}"
    );
    assert!(extra.is_empty(), "registered, in no owner table: {extra:?}");
}

#[test]
fn every_registered_id_is_in_the_range_of_a_named_suite_that_iterates_its_table() {
    for &(id, what) in MUTANTS {
        let covering: Vec<&Suite> = SUITES
            .iter()
            .filter(|s| (s.lo..=s.hi).contains(&id))
            .collect();
        assert!(!covering.is_empty(), "mutant {id} ({what}) has no suite");
    }
    for s in SUITES {
        let src = read(s.file);
        let name = s.test.rsplit("::").next().expect("a test name");
        assert!(
            src.contains(&format!("fn {name}(")),
            "{}: no test `{name}`",
            s.file
        );
        assert!(
            src.contains(s.marker),
            "{}: does not mention {}",
            s.file,
            s.marker
        );
        assert!(
            src.contains("with("),
            "{}: the suite never switches a mutant on",
            s.file
        );
        for id in registered()
            .into_iter()
            .filter(|id| (s.lo..=s.hi).contains(id))
        {
            if CACHE_IDS.contains(&id) {
                assert!(
                    src.contains(&format!("{id},")),
                    "{}: no case for {id}",
                    s.file
                );
            }
        }
    }
    let ranges: Vec<(u32, u32)> = SUITES.iter().map(|s| (s.lo, s.hi)).collect();
    assert!(
        ranges.windows(2).all(|w| w[0].1 < w[1].0),
        "ascending, disjoint"
    );
    for &(owner, lo, hi) in BLOCKS {
        let has_ids = MUTANTS.iter().any(|m| (lo..=hi).contains(&m.0));
        let covered = SUITES.iter().any(|s| s.lo <= lo && hi <= s.hi);
        assert!(!has_ids || covered, "block {owner} has ids but no suite");
    }
}

#[test]
fn every_named_suite_passes_when_the_test_binary_runs_it() {
    let exe = std::env::current_exe().expect("the test binary");
    let mut running: Vec<(&Suite, std::process::Child)> = Vec::new();
    // one test may cover two ranges (the driver's `600..=639` and `660..=669`): run it once
    for s in SUITES.iter().filter(|s| !s.native) {
        if running.iter().any(|(r, _)| r.test == s.test) {
            continue;
        }
        let child = std::process::Command::new(&exe)
            .args([
                "--exact",
                &format!("machine::sb::{}", s.test),
                "--test-threads=1",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("the test binary starts");
        running.push((s, child));
    }
    assert!(running.len() >= 9, "the suites of the always-on blocks run");
    let mut failures = Vec::new();
    for (s, child) in running {
        let out = child.wait_with_output().expect("the suite ends");
        let text = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || !text.contains("test result: ok. 1 passed") {
            failures.push(format!("{}:\n{text}", s.test));
        }
    }
    assert!(
        failures.is_empty(),
        "suites that did not kill: {failures:#?}"
    );
}

#[test]
fn the_site_scanner_reads_calls_with_a_literal_id_and_nothing_else() {
    let src = "if mutant(12) {}\nlet x = is_active( 7 );\npick(3, a, b)\nif m(124) {}\n\
               // mutant(99)\nfn mutant(id: u32) {}\nmutant(*id)\nxm(5)\nsome_mutant(8)\n";
    let got: Vec<u32> = sites_in(src).into_iter().collect();
    assert_eq!(got, vec![3, 7, 12, 124]);
}

#[test]
fn the_checks_notice_a_wrong_registry() {
    let mut reg = registered();
    let all = owner_tables();
    assert!(all.difference(&reg).next().is_none());
    reg.remove(&650);
    assert_eq!(all.difference(&reg).copied().collect::<Vec<_>>(), vec![650]);
    reg.insert(777);
    assert_eq!(reg.difference(&all).copied().collect::<Vec<_>>(), vec![777]);
    assert_eq!(block_of(777), Some("comparator"));
    assert!(SUITES.iter().all(|s| !(s.lo..=s.hi).contains(&777)));
}
