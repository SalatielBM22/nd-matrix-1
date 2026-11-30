//! The core probe of `docs/research/sharc-seq/` (`gen_core_probe.py`) against the simulator.
//!
//! VERIFIED: `core_measured.txt` is the output of `core.asm` on the CCES 2.12.1 ADSP-21489
//! simulator: ASTAT after 19 single instructions with `AF` preset to 1, and `TCOUNT` after
//! starting and stopping the core timer with 0 to 6 and 0 to 4 NOPs in between. The test runs
//! the same machine code on a `Core`; `core_names.json` names each output word.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/core_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/core_measured.txt");
const NAMES: &str = include_str!("../../../../docs/research/sharc-seq/core_names.json");

/// Words that differ between the model and the simulator, as `name: got want`.
fn differences() -> Vec<String> {
    let f = Fixture::parse(FIXTURE);
    let want = measured(MEASURED);
    let mut c = Core::new(&[]);
    let got = f
        .run(&mut c, 2_000_000)
        .unwrap_or_else(|e| panic!("model did not finish the probe: {e}"));
    assert_eq!(got.len(), want.len());
    let names: Vec<&str> = NAMES
        .split('"')
        .skip(1)
        .step_by(2)
        .skip_while(|n| *n != "names")
        .skip(1)
        .collect();
    (0..got.len())
        .filter(|&i| got[i] != want[i])
        .map(|i| {
            format!(
                "{}: got {:#x} want {:#x}",
                names.get(i).copied().unwrap_or("done"),
                got[i],
                want[i]
            )
        })
        .collect()
}

#[test]
fn model_runs_the_core_probe_like_the_simulator() {
    let bad = differences();
    assert!(
        bad.is_empty(),
        "{} words differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
