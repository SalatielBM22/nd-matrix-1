//! Steady-state cost per loop iteration against the simulators (bean `ns4-f8ya`).
//!
//! VERIFIED: `cost_steady_measured.txt` is the output of `gen_cost_probe.py --skip-hangs` on the CCES
//! 2.12.1 ADSP-21489 simulator and `cost_steady21_measured.txt` the full probe on the ADSP-21571
//! cycle-accurate simulator (`docs/research/sharc-seq/`, own sources). Each case runs an `LCNTR`
//! loop of N = 8 and N = 40 iterations, twice (cold, warm); the stored word is the `EMUCLK`
//! difference + 1. The cost per iteration is `(c40 - c8) / 32` (`cost_steady_table.py`). The model
//! counts one cycle per instruction; `cycle_costs.rs` adds the opt-in extras these rows pin.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FX: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady_fixture.txt");
const ME: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady_measured.txt");
const NA: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady_names.json");
const FX21: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady21_fixture.txt");
const ME21: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady21_measured.txt");
const NA21: &str = include_str!("../../../../docs/research/sharc-seq/cost_steady21_names.json");

fn names(json: &str) -> Vec<&str> {
    let q: Vec<&str> = json.split('"').skip(1).step_by(2).collect();
    let at = q.iter().position(|n| *n == "names").expect("names key");
    q[at + 1..].to_vec()
}

/// Cycles per iteration of `case` on the warm pass: `(c40 - c8) / 32`, in 1/32 cycle units.
fn per_iteration(words: &[u32], names: &[&str], case: &str) -> i64 {
    let half = names.len() / 2;
    let at = |n: &str| {
        names
            .iter()
            .position(|x| *x == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    let i = at(&format!("{case} N8 #2"));
    assert_eq!(names[i + 1], format!("{case} N40 #2"));
    assert!(i >= half);
    i64::from(words[i + 1]) - i64::from(words[i])
}

fn model(fx: &str, plus: bool, costs: bool) -> Vec<u32> {
    let mut c = Core::new(&[]);
    c.sharc_plus = plus;
    c.cycle_costs = costs;
    Fixture::parse(fx)
        .run(&mut c, 2_000_000)
        .expect("steady probe ran")
}

/// `(case, cycles per iteration x 32)` the simulator shows on the 21489 warm pass.
const SIM_21489: [(&str, i64); 8] = [
    ("nop", 32),
    ("pm read", 32),
    ("dual read", 64),
    ("dual read x4", 256),
    ("dual read split", 32),
    ("dual read x4 split", 128),
    ("comp + not-taken jump + nop", 128),
    ("comp + taken jump over nop", 112),
];

#[test]
fn the_21489_simulator_costs_a_dual_read_one_extra_cycle_only_inside_one_block() {
    let n = names(NA);
    let sim = measured(ME);
    for (case, want) in SIM_21489 {
        assert_eq!(per_iteration(&sim, &n, case), want, "{case}");
    }
}

#[test]
fn the_21571_simulator_has_the_same_block_conflict() {
    let n = names(NA21);
    let sim = measured(ME21);
    assert_eq!(per_iteration(&sim, &n, "dual read x4"), 256);
    assert_eq!(per_iteration(&sim, &n, "dual read x4 split"), 128);
    assert_eq!(per_iteration(&sim, &n, "dual read + alu x4"), 256);
    assert_eq!(per_iteration(&sim, &n, "pm read x4"), 128);
}

#[test]
fn the_model_without_costs_counts_a_dual_read_as_one_cycle() {
    let n = names(NA);
    let m = model(FX, false, false);
    assert_eq!(per_iteration(&m, &n, "dual read"), 32);
    assert_eq!(per_iteration(&m, &n, "dual read x4"), 128);
}

#[test]
fn with_the_costs_on_the_model_reproduces_the_dual_read_rows_on_both_targets() {
    for (fx, na, me, plus, cases) in [
        (
            FX,
            NA,
            ME,
            false,
            &[
                "dual read",
                "dual read x4",
                "dual read split",
                "dual read x4 split",
                "pm read",
            ][..],
        ),
        (
            FX21,
            NA21,
            ME21,
            true,
            &[
                "dual read x4",
                "dual read x4 split",
                "dual read + alu x4",
                "pm read x4",
            ][..],
        ),
    ] {
        let (n, sim, m) = (names(na), measured(me), model(fx, plus, true));
        for case in cases {
            assert_eq!(
                per_iteration(&m, &n, case),
                per_iteration(&sim, &n, case),
                "{case} plus={plus}"
            );
        }
    }
}
