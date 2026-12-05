//! ADI libdsp routines: documented cycle counts, the CCES simulator and the model (bean `ns4-vhdf`).
//!
//! VERIFIED: `LIBDSP` pins, for seven libdsp routines built from the CCES 2.12.1 sources
//! (`docs/research/sharc-seq/libdsp_cycles/`), the `EMUCLK` difference around one call on the
//! CCES ADSP-21489 simulator (pass 1 cold, pass 2 warm, `sim_run.py`, output of the same `.dxe`),
//! next to the figure ADI prints in the routine's own header (`SHARC/lib/src/libdsp_src/*.asm`,
//! "Measured for an ADSP-21469 using version 3.3.4.11 of the ADSP-214xx Family Simulator", call
//! overhead included). Each stored word includes the 1 cycle of the second `EMUCLK` read.
//!
//! The model fixture holds ADI machine code, so it is never committed (D20, D128): the model
//! column is checked only when `.reference/libdsp_cycles_fixture.txt` (or `NS4_LIBDSP_FIXTURE`)
//! exists, built as described in `docs/research/cces-cycle-model-check.md`. The model counts one
//! cycle per instruction (`timer.rs`), so it runs 0.5 to 7.7 % below the simulator on these routines;
//! with the opt-in cycle costs (`cycle_costs.rs`, bean `ns4-f8ya`) it runs 0.3 to 6.3 % below.
use super::probe_fixture::Fixture;
use super::Core;

/// One routine: name, ADI header figure (if any), simulator pass 1 and pass 2, model.
struct Row {
    name: &'static str,
    documented: Option<u32>,
    sim_cold: u32,
    sim_warm: u32,
    model: u32,
    /// The model with the opt-in cycle costs (`cycle_costs.rs`).
    model_costed: u32,
}

/// VERIFIED: sim columns = `sim_run.py libdsp_cycles.dxe --count 14` on CCES 2.12.1 (ADSP-21489
/// simulator), `model` = this module's fixture run, `documented` = ADI header, as above. N = 100
/// samples, `firf` 16 taps, `biquad` 2 sections, `cfft` 64 points.
const LIBDSP: [Row; 7] = [
    Row {
        name: "vecsaddf pm/pm (SIMD)",
        documented: Some(137),
        sim_cold: 143,
        sim_warm: 136,
        model: 129,
        model_costed: 131,
    },
    Row {
        name: "vecvmltf pm,pm->dm (SIMD)",
        documented: Some(140),
        sim_cold: 148,
        sim_warm: 140,
        model: 132,
        model_costed: 134,
    },
    Row {
        name: "firf 100 samples 16 taps",
        documented: Some(1228),
        sim_cold: 1253,
        sim_warm: 1232,
        model: 1175,
        model_costed: 1177,
    },
    Row {
        name: "cfft 64 points (SIMD)",
        documented: Some(1158),
        sim_cold: 1152,
        sim_warm: 1139,
        model: 1112,
        model_costed: 1114,
    },
    Row {
        name: "vecdotf 100 (SIMD)",
        documented: None,
        sim_cold: 143,
        sim_warm: 143,
        model: 132,
        model_costed: 134,
    },
    Row {
        name: "vecsmltf pm (no-simd)",
        documented: Some(226),
        sim_cold: 226,
        sim_warm: 226,
        model: 221,
        model_costed: 223,
    },
    Row {
        name: "biquad 100 samples 2 sections (no-simd)",
        documented: Some(1546),
        sim_cold: 1567,
        sim_warm: 1550,
        model: 1543,
        model_costed: 1545,
    },
];

/// ADI's `firf_vec.asm` header: `91 + nc + ns * (13 + nc)`, `nc = ((taps - 6) / 2) * 2`,
/// `ns = (samples - 2) / 2`.
fn firf_documented(samples: u32, taps: u32) -> u32 {
    let nc = (taps - 6) / 2 * 2;
    let ns = (samples - 2) / 2;
    91 + nc + ns * (13 + nc)
}

/// ADI's `biquad_vec_nonSIMD.asm` header: `46 + samples * (5 + 5 * taps)` (`taps` = sections).
fn biquad_documented(samples: u32, sections: u32) -> u32 {
    46 + samples * (5 + 5 * sections)
}

fn fixture_path() -> std::path::PathBuf {
    std::env::var_os("NS4_LIBDSP_FIXTURE").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../.reference/libdsp_cycles_fixture.txt")
        },
        Into::into,
    )
}

/// Runs the local fixture in the model: the 14 `EMUCLK` words (pass 1, pass 2 per routine), or
/// `None` when the fixture is not on this machine.
fn model_words() -> Option<Vec<u32>> {
    model_words_with(false)
}

/// As [`model_words`], with the opt-in cycle costs (`cycle_costs.rs`) on or off.
fn model_words_with(costs: bool) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(fixture_path()).ok()?;
    let f = Fixture::parse(&text);
    let mut c = Core::new(&[]);
    c.cycle_costs = costs;
    Some(
        f.run(&mut c, 2_000_000)
            .unwrap_or_else(|e| panic!("model did not finish the libdsp probe: {e}")),
    )
}

#[test]
fn the_documented_formulas_reproduce_the_printed_counts() {
    assert_eq!(firf_documented(100, 16), 1228);
    assert_eq!(biquad_documented(100, 2), 1546);
}

#[test]
fn the_documented_figures_in_the_table_are_the_adi_header_values() {
    let doc = |n: &str| {
        LIBDSP
            .iter()
            .find(|r| r.name.starts_with(n))
            .unwrap()
            .documented
    };
    assert_eq!(doc("firf"), Some(firf_documented(100, 16)));
    assert_eq!(doc("biquad"), Some(biquad_documented(100, 2)));
    // `37 + N` (vecsaddpp.asm), `40 + 2 * (N / 2)` (vecvmltppd.asm), `26 + 2 * N`
    // (vecsmltpp_nonSIMD.asm), table row 64 of cfftn_simd.asm
    assert_eq!(doc("vecsaddf"), Some(37 + 100));
    assert_eq!(doc("vecvmltf"), Some(40 + 2 * (100 / 2)));
    assert_eq!(doc("vecsmltf"), Some(26 + 2 * 100));
    assert_eq!(doc("cfft"), Some(1158));
}

#[test]
fn the_simulator_reproduces_the_documented_counts_on_the_warm_pass() {
    for r in &LIBDSP {
        let Some(doc) = r.documented else { continue };
        let tol = if r.name.starts_with("cfft") { 20 } else { 4 };
        assert!(
            r.sim_warm.abs_diff(doc) <= tol,
            "{}: simulator {} vs documented {}",
            r.name,
            r.sim_warm,
            doc
        );
    }
}

#[test]
fn the_cold_pass_never_costs_less_than_the_warm_pass() {
    for r in &LIBDSP {
        assert!(r.sim_cold >= r.sim_warm, "{}", r.name);
    }
}

#[test]
fn the_model_counts_fewer_cycles_than_the_simulator_on_every_routine() {
    for r in &LIBDSP {
        assert!(r.model < r.sim_warm, "{}", r.name);
        // within 8 % of the simulator
        assert!(r.sim_warm - r.model <= r.sim_warm * 8 / 100, "{}", r.name);
    }
}

#[test]
fn the_model_reproduces_its_pinned_counts_when_the_local_fixture_exists() {
    let Some(words) = model_words() else {
        eprintln!("libdsp fixture not present, skipped");
        return;
    };
    assert_eq!(words.len(), 2 * LIBDSP.len());
    for (i, r) in LIBDSP.iter().enumerate() {
        assert_eq!(words[2 * i], r.model, "{} pass 1", r.name);
        assert_eq!(words[2 * i + 1], r.model, "{} pass 2", r.name);
    }
}

#[test]
fn the_costed_model_is_at_least_as_close_to_the_simulator_on_every_routine() {
    let closer = LIBDSP
        .iter()
        .filter(|r| r.sim_warm.abs_diff(r.model_costed) <= r.sim_warm.abs_diff(r.model))
        .count();
    assert_eq!(closer, LIBDSP.len());
    // never above the simulator on these routines, and every one within 7 %
    for r in &LIBDSP {
        assert!(
            r.model < r.model_costed && r.model_costed <= r.sim_warm,
            "{}",
            r.name
        );
        assert!(
            r.sim_warm - r.model_costed <= r.sim_warm * 7 / 100,
            "{}",
            r.name
        );
    }
}

#[test]
fn the_costed_model_reproduces_its_pinned_counts_when_the_local_fixture_exists() {
    let Some(words) = model_words_with(true) else {
        eprintln!("libdsp fixture not present, skipped");
        return;
    };
    for (i, r) in LIBDSP.iter().enumerate() {
        assert_eq!(words[2 * i], r.model_costed, "{} pass 1", r.name);
        assert_eq!(words[2 * i + 1], r.model_costed, "{} pass 2", r.name);
    }
}
