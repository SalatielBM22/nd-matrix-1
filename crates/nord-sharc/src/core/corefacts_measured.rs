//! The core probe of `docs/research/sharc-seq/` (`gen_core_probe.py`) against the simulator.
//!
//! VERIFIED: `corefacts_measured.txt` is the output of `core.asm` on the CCES 2.12.1 ADSP-21489
//! simulator: ASTAT after 19 single instructions with `AF` preset to 1, and `TCOUNT` after
//! starting and stopping the core timer with 0 to 6 and 0 to 4 NOPs in between. The test runs
//! the same machine code on a `Core`; `corefacts_names.json` names each output word.
use super::probe_fixture::{measured, Fixture};
use super::Core;

const FIXTURE: &str = include_str!("../../../../docs/research/sharc-seq/corefacts_fixture.txt");
const MEASURED: &str = include_str!("../../../../docs/research/sharc-seq/corefacts_measured.txt");
const NAMES: &str = include_str!("../../../../docs/research/sharc-seq/corefacts_names.json");

/// Names of the words the model is known to get wrong (see the module comment).
fn known_divergence(name: &str) -> bool {
    const SRCU_LATENCY: [&str; 7] = [
        "srcu.a_mrf_on.",
        "srcu.b_mrb_on.",
        "srcu.c_rmrf_on.",
        "srcu.d_plain_on.",
        "srcu.e_preset_back.",
        "srcu.lat0.",
        "srcu.rd0.",
    ];
    SRCU_LATENCY.iter().any(|p| name.starts_with(p))
        || (name.starts_with("addr.") && (name.ends_with(".faddr") || name.ends_with(".daddr")))
}

/// Words that differ between the model and the simulator, as `name: got want`.
fn differences() -> Vec<(String, String)> {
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
            let name = names.get(i).copied().unwrap_or("done").to_string();
            (name, format!("got {:#x} want {:#x}", got[i], want[i]))
        })
        .collect()
}

#[test]
fn model_matches_the_simulator_except_the_documented_divergences() {
    let bad: Vec<String> = differences()
        .into_iter()
        .filter(|(n, _)| !known_divergence(n))
        .map(|(n, d)| format!("{n}: {d}"))
        .collect();
    assert!(
        bad.is_empty(),
        "{} new differences:
{}",
        bad.len(),
        bad.join(
            "
"
        )
    );
}

/// Fails once the model learns the SRCU effect latency or FADDR/DADDR (then shorten the list).
#[test]
fn the_documented_divergences_still_exist() {
    let d = differences();
    for key in [
        "srcu.a_mrf_on.",
        "srcu.lat0.",
        "srcu.rd0.",
        "addr.0.faddr",
        "addr.0.daddr",
        "addr.db.daddr",
    ] {
        assert!(
            d.iter().any(|(n, _)| n.starts_with(key)),
            "{key} no longer differs: update the list"
        );
    }
}

/// One instruction after the toggle the swap is in effect (the simulator, both targets).
#[test]
fn srcu_is_in_effect_one_instruction_after_the_toggle() {
    let d = differences();
    for k in 1..4 {
        assert!(
            !d.iter()
                .any(|(n, _)| n.starts_with(&format!("srcu.lat{k}."))
                    || n == &format!("srcu.rd{k}.mr0f")),
            "lat{k} differs"
        );
    }
}

/// STKYx pairs with STKYy in SIMD moves (VERIFIED on the 21489 and 21571 simulators).
#[test]
fn simd_stky_moves_pair_with_stkyy() {
    assert!(!differences().iter().any(|(n, _)| n.starts_with("stky.")));
}

/// ADSP-21571 simulator, `gen_corefacts_probe.py ovf2`: 33 nested CALLs, then popping 34 times.
const OVF2_21571: &str =
    include_str!("../../../../docs/research/sharc-seq/corefacts_ovf2_measured.txt");

/// The model's SHARC+ PC stack after the same 33 nested calls matches the simulator: PCSTKP 30,
/// the first 30 return addresses kept (the simulator pops the newest first), then the empty value.
#[test]
fn sharc_plus_pc_stack_overflow_matches_the_21571_simulator() {
    let w = measured(OVF2_21571);
    let (pcstkp, pops) = (w[0], &w[2..36]);
    let ret = &w[37..37 + 33];
    let mut c = Core::new(&[]);
    c.sharc_plus = true;
    c.push_return(pops[29]); // the probe's own call from `start` is the bottom entry
    for r in ret {
        c.push_return(*r);
    }
    assert_eq!(c.read_ureg(0x65), pcstkp);
    let mut kept = c.return_addresses().to_vec();
    kept.reverse();
    assert_eq!(kept, pops[..30].to_vec(), "the first 30 pushes are kept");
    assert_eq!(pops[30], 0x7FFF_FFFF, "empty PCSTK on SHARC+");
}

/// ADSP-21571 simulator, `gen_corefacts_probe.py ovf6 --plus`: `PUSH PCSTK` to 29, 30, 31 and 32
/// entries with `SOVFI` masked; IRPTL, STKY and PCSTKP after each step (3 words per step).
const OVF6_21571: &str =
    include_str!("../../../../docs/research/sharc-seq/corefacts_ovf6_measured.txt");

/// `SOVFI` is latched when the SHARC+ PC stack becomes full (30 entries), not at 29, and stays
/// latched through the lost pushes 31 and 32; STKY and PCSTKP equal the simulator at every step.
/// The simulator latches IRPTL bit 7, the model vector 3 (bit 3): both are compared as set/clear.
#[test]
fn sharc_plus_sovfi_latches_when_the_pc_stack_becomes_full() {
    let w = measured(OVF6_21571);
    let mut c = Core::new(&[]);
    c.sharc_plus = true;
    let mut pushed = 0;
    for (step, target) in [(1, 29), (2, 30), (4, 31), (5, 32)] {
        while pushed < target {
            c.push_return(0x200 + pushed);
            pushed += 1;
        }
        let (irptl, stky, pcstkp) = (w[3 * step], w[3 * step + 1], w[3 * step + 2]);
        assert_eq!(
            c.read_ureg(0x7A) & 8 != 0,
            irptl != 0,
            "latch after {target} pushes"
        );
        assert_eq!(c.read_ureg(0x78), stky, "STKY after {target} pushes");
        assert_eq!(c.read_ureg(0x65), pcstkp, "PCSTKP after {target} pushes");
    }
}

/// ADSP-21571 simulator, `ovf3 --plus`: 34 nested CALLs with `SOVFI` masked, then 35 RTS, each
/// `retN` logging N. The first RTS after the deepest call returns to `ret28` (the entry that was
/// the 30th stored), so the four lost return addresses are skipped and the chain unwinds to the
/// caller.
const OVF3_21571: &str =
    include_str!("../../../../docs/research/sharc-seq/corefacts_ovf3_measured.txt");

#[test]
fn sharc_plus_rts_after_an_overflow_returns_to_the_thirtieth_stored_address() {
    let w = measured(OVF3_21571);
    let log = &w[35..35 + 35];
    assert_eq!(
        log[0], 34,
        "the deepest level falls through into its own ret34"
    );
    let rest: Vec<u32> = (0..=28).rev().collect();
    assert_eq!(
        &log[1..30],
        &rest[..],
        "then ret28 .. ret0: ret29 .. ret33 never run"
    );
    assert!(
        log[30..].iter().all(|&v| v == 0),
        "the rest of the log is untouched"
    );
}
