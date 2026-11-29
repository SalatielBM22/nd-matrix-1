//! Live audio through the whole engine with the real firmware images: ARM0 boot stream and a key
//! through ARM0, the tone chips, the FX chain and the host buffer (bean `ns4-lle4`,
//! `docs/research/lle4-live-audio.md`).
//!
//! Needs local, never committed data (D20, D128); without it the test prints `SKIPPED` and passes:
//!
//! ```text
//! NS4_LLE_DIR=DIR   layout of `nord_lle::load`, plus
//!   DIR/arm/boot_log.jsonl   `tools/arm_bulk_tables.py capture` (the ARM boot's DSP messages)
//!   DIR/arm/eeprom.bin       256 KB EEPROM with an organ program that has an effect enabled
//!                            (research note: "B3 Old Forest")
//! ```
use nord_core::lle_io::{link, LleEvent, LleInput};
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::load::{
    build_chips, default_routes, master_volume_message, parse_boot_log, read_dir, BootLogArm,
};
use std::path::{Path, PathBuf};

/// ARM timer ticks of the run (0.25 s of virtual time) and the key window inside it.
const TICKS: u64 = 6000;
const KEY_ON: u64 = 2000;
const KEY_OFF: u64 = 5000;

fn dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var("NS4_LLE_DIR").ok()?);
    // every file the test reads: ARM0 (code, SRAM, the EEPROM that holds the organ program), the
    // boot stream, and all eight DSP cores (`counted == 0` and the SY / ORG core 1 asserts need
    // them, the FX chain and PNO core 1 carry the audio)
    let need = [
        "arm/bank0_CODE.bin",
        "arm/bank0_SRAM.bin",
        "arm/eeprom.bin",
        "arm/boot_log.jsonl",
        "PNO/core1_sram.bin",
        "PNO/core2_sram.bin",
        "ORG/core1_sram.bin",
        "ORG/core2_sram.bin",
        "SY/core1_sram.bin",
        "SMP/core1_sram.bin",
        "FX/core1_sram.bin",
        "FX/core2_sram.bin",
    ];
    need.iter().all(|f| d.join(f).exists()).then_some(d)
}

/// Peak and RMS of the finite samples of `l` and `r`, and the count of non-zero frames.
fn level(l: &[f32], r: &[f32]) -> (f32, f64, usize) {
    let v = || l.iter().chain(r).copied().filter(|x| x.is_finite());
    let peak = v().fold(0f32, |m, x| m.max(x.abs()));
    let ss: f64 = v().map(|x| f64::from(x).powi(2)).sum();
    let nz = l
        .iter()
        .zip(r)
        .filter(|(a, b)| **a != 0.0 || **b != 0.0)
        .count();
    (peak, (ss / v().count().max(1) as f64).sqrt(), nz)
}

struct Run {
    digest: u64,
    left: Vec<f32>,
    right: Vec<f32>,
    /// `(name, out peak, out rms, first non-zero tick, non-finite)` per node.
    nodes: Vec<(String, f32, f64, Option<u64>, u64)>,
    sent: Vec<((u8, u8), u64)>,
    counted: u64,
}

/// `keys` false is the control run: same boot stream and volume event, no key.
fn run(d: &Path, keys: bool) -> Run {
    let images = read_dir(d).unwrap();
    let chips = build_chips(&images).unwrap();
    let routes = default_routes(&chips);
    let im = images.arm.as_ref().expect("ARM images");
    let arm = Arm0::boot(&im.code, &im.sram, im.eeprom.as_deref()).unwrap();
    let mut boot = parse_boot_log(&std::fs::read_to_string(d.join("arm/boot_log.jsonl")).unwrap());
    // the ARM only sends the FX master level on a volume event (muted until then)
    boot.push(master_volume_message(127));
    let arm: Box<dyn ArmHost> = Box::new(BootLogArm::new(arm, boot));
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact).unwrap();
    let (mut host, mut eng) = link(64);
    for tick in 0..TICKS {
        for (at, ev) in [
            (
                KEY_ON,
                LleEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                },
            ),
            (
                KEY_OFF,
                LleEvent::NoteOff {
                    channel: 0,
                    note: 60,
                    velocity: 0,
                },
            ),
        ] {
            if keys && at == tick {
                assert!(host.events.push(ev));
            }
        }
        e.drain(&mut eng.events);
        e.step().unwrap();
    }
    let nodes = e
        .node_names()
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let o = &e.bus.node_levels[i].output;
            (
                n.clone(),
                o.peak,
                o.rms(),
                o.first_nonzero_tick,
                o.non_finite,
            )
        })
        .collect();
    let sent = e.router.sent.iter().map(|(k, v)| (*k, *v)).collect();
    let counted = e.router.counted;
    let (left, right) = (e.host().left.clone(), e.host().right.clone());
    Run {
        digest: e.digest(),
        left,
        right,
        nodes,
        sent,
        counted,
    }
}

#[test]
fn a_key_through_arm_dsp_and_the_fx_chain_gives_a_deterministic_non_silent_host_buffer() {
    let Some(d) = dir() else {
        eprintln!(
            "SKIPPED: NS4_LLE_DIR unset or incomplete (see docs/research/lle4-live-audio.md)"
        );
        return;
    };
    let (a, b) = (run(&d, true), run(&d, true));
    let ctl = run(&d, false);
    for (n, peak, rms, first, nf) in &a.nodes {
        eprintln!("out {n:<5} peak {peak:.6} rms {rms:.6} first {first:?} non-finite {nf}");
    }
    let (peak, rms, nz) = level(&a.left, &a.right);
    eprintln!(
        "host {} frames, non-zero {nz}, peak {peak:.6}, rms {rms:.6}; routed {:?}; counted {}; digest {:016x}",
        a.left.len(),
        a.sent,
        a.counted,
        a.digest
    );
    let out = |n: &str| a.nodes.iter().find(|x| x.0 == n).unwrap();
    let sent = |c: u8, k: u8| a.sent.iter().find(|x| x.0 == (c, k)).map_or(0, |x| x.1);
    assert!(
        a.nodes.iter().all(|x| x.4 == 0),
        "no non-finite sample on any bus"
    );
    assert!(sent(3, 0) > 0, "SY is addressed by the boot stream");
    assert!(sent(2, 1) > 0, "ORG core 1 is driven");
    assert_eq!(a.counted, 0, "every message has a chip");
    // the key causes the sound: it starts after the key (bus ticks run about 0.904 per ARM tick,
    // the onset was 1,809 for a key at 2,000), the FX chain follows the tone chip, and the same
    // run without the key is silent on the tone chip, the FX chain and the host
    let (pno, fx) = (out("pno1"), out("fx1"));
    assert!(pno.1 > 1e-3, "the key makes the tone chip sound: {}", pno.1);
    assert!(fx.1 > 1e-3, "the FX chain passes it: {}", fx.1);
    let first = |n: &(String, f32, f64, Option<u64>, u64)| n.3.expect("a first non-zero tick");
    assert!(
        first(pno) as f64 >= 0.85 * KEY_ON as f64,
        "pno1 sounded at bus tick {} before the key at ARM tick {KEY_ON}",
        first(pno)
    );
    assert!(
        first(fx) >= first(pno),
        "the FX chain cannot lead the tone chip"
    );
    assert!(
        nz > 0 && peak > 1e-3 && peak.is_finite(),
        "the host buffer is not silent"
    );
    let (cp, _, cn) = level(&ctl.left, &ctl.right);
    let cout = |n: &str| ctl.nodes.iter().find(|x| x.0 == n).unwrap().1;
    eprintln!(
        "control (no key): pno1 {} fx1 {} host peak {cp} non-zero {cn}",
        cout("pno1"),
        cout("fx1")
    );
    assert_eq!(
        (cout("pno1"), cout("fx1"), cn),
        (0.0, 0.0, 0),
        "no key, no sound"
    );
    assert_eq!(
        a.digest, b.digest,
        "ARM, DSP state, counters and buses repeat"
    );
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(
        bits(&a.left),
        bits(&b.left),
        "left host buffer is bit identical"
    );
    assert_eq!(
        bits(&a.right),
        bits(&b.right),
        "right host buffer is bit identical"
    );
}
