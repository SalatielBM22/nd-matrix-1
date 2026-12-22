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

/// The same probe on the ADSP-21571. VERIFIED: ASTAT after the 19 instructions is as on the 21489,
/// and every `TCOUNT` read is exactly 5 below it (`995 - k` against `1000 - k`): the cycle-accurate
/// SHARC+ simulator spends 5 more cycles around `BIT SET MODE2`, with the same slope and stop rule.
/// The model counts one cycle per instruction (`timer.rs`), so it reads 5 high there.
#[test]
fn the_sharc_plus_timer_reads_five_below_the_model() {
    let f = Fixture::parse(include_str!(
        "../../../../docs/research/sharc-seq/core21_fixture.txt"
    ));
    let want = measured(include_str!(
        "../../../../docs/research/sharc-seq/core21_measured.txt"
    ));
    let mut c = Core::new(&[]);
    c.sharc_plus = true;
    let got = f.run(&mut c, 1_000_000).expect("the probe runs");
    let timer = got.len() - 106..got.len() - 1;
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        let offset = if timer.contains(&i) { 5 } else { 0 };
        assert_eq!(*g, w + offset, "word {i}");
    }
}
