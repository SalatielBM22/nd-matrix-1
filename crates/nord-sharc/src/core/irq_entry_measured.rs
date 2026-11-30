//! The interrupt entry-latency probe of `docs/research/sharc-seq/` against the simulator.
//!
//! VERIFIED: `irqentry_measured.txt` is the output of `irqentry.asm` (generator
//! `gen_irq_entry_probe.py`) on the CCES 2.12.1 ADSP-21489 simulator. The probe copies a vector
//! (`r1 = tcount; r2 = r5; rti; nop`) into vectors 4 (`TMZHI`) and 38 (`SFT0I`) of the internal
//! table at normal-word `0x8C000`, runs the core timer and counts instructions in R5. Per case it
//! stores R3 (TCOUNT before the interrupt), R1 (TCOUNT in the vector's first instruction), R2 (R5
//! there), R5 and R6 (TCOUNT at the end). The test runs the same machine code, with the vector
//! words as ISA words, on a `Core`.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/irqentry_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/irqentry_measured.txt");
const WORDS: usize = 5;

fn run() -> (Vec<u32>, Vec<u32>) {
    let f = Fixture::parse(FIXTURE);
    let mut c = Core::new(&[]);
    c.mode1 |= super::interrupts::IRPTEN;
    let got = f
        .run(&mut c, 1_000_000)
        .unwrap_or_else(|e| panic!("probe did not finish: {e}"));
    (got, measured(MEASURED))
}

#[test]
fn model_takes_interrupts_like_the_simulator() {
    let (got, want) = run();
    assert_eq!(got.len(), want.len());
    let bad: Vec<String> = (0..got.len() / WORDS)
        .filter(|&i| got[WORDS * i..WORDS * (i + 1)] != want[WORDS * i..WORDS * (i + 1)])
        .map(|i| {
            format!(
                "case {i}: got {:x?} want {:x?}",
                &got[WORDS * i..WORDS * (i + 1)],
                &want[WORDS * i..WORDS * (i + 1)]
            )
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{} cases differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
    assert_eq!(got.last(), want.last(), "done flag");
}
