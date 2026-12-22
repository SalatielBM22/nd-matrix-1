//! Dry against wet through FX Core1 in the unified engine (D455), real firmware images: an organ
//! key, the opt-in pump run without the edit (dry) and with `kRvbType` = 3 (wet).
//! `docs/research/lle-engine-fx-effect.md`.
//!
//! Needs local, never committed data (D20, D128); without it the test prints `SKIPPED` and passes:
//! `NS4_LLE_DIR=DIR` with `arm/{bank0_CODE.bin,bank0_SRAM.bin,eeprom.bin,boot_log.jsonl}` (the
//! EEPROM holds "B3 Old Forest") and `{PNO,FX}/core{1,2}_sram.bin`.
//!
//! ```text
//! NS4_LLE_DIR=$PWD/.reference/img cargo test --release -p nord-lle --test fx_effect -- --nocapture
//! ```
use nord_core::lle_io::{link, LleEvent, LleInput};
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::fx_effect::FxEffect;
use nord_lle::load::{
    build_chips, default_routes, master_volume_message, parse_boot_log, read_dir, BootLogArm,
};
use nord_sharc::audio_clock::FRAME_RATE_HZ;
use std::path::{Path, PathBuf};

const TICKS: u64 = 14_000;
const KEY_ON: u64 = 2000;
const KEY_OFF: u64 = 5000;
/// Seconds of the host buffer: the held note, then the first stretch after the key is up.
const NOTE: (f64, f64) = (0.10, 0.20);
const TAIL: (f64, f64) = (0.22, 0.40);
const LATE: (f64, f64) = (0.40, 0.58);

fn dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var("NS4_LLE_DIR").ok()?);
    let need = [
        "arm/bank0_CODE.bin",
        "arm/bank0_SRAM.bin",
        "arm/eeprom.bin",
        "arm/boot_log.jsonl",
        "PNO/core1_sram.bin",
        "PNO/core2_sram.bin",
        "FX/core1_sram.bin",
        "FX/core2_sram.bin",
    ];
    need.iter().all(|f| d.join(f).exists()).then_some(d)
}

/// RMS in dB of both channels over `window` seconds.
fn rms_db(l: &[f32], r: &[f32], window: (f64, f64)) -> f64 {
    let at = |s: f64| ((s * FRAME_RATE_HZ) as usize).min(l.len());
    let range = at(window.0)..at(window.1);
    assert!(!range.is_empty(), "window {window:?} is past the run");
    let ss: f64 = l[range.clone()]
        .iter()
        .chain(&r[range.clone()])
        .map(|&x| f64::from(x).powi(2))
        .sum();
    10.0 * (ss / (2 * range.len()) as f64).log10()
}

struct Run {
    left: Vec<f32>,
    right: Vec<f32>,
    /// Digest of the tone chip PNO core 1 (the organ lane).
    pno1: u64,
    /// Routine pointers of the multi-tap reverb sent to FX core 1.
    reverb_stages: usize,
}

fn run(d: &Path, effect: FxEffect) -> Run {
    let images = read_dir(d).unwrap();
    let chips = build_chips(&images).unwrap();
    let routes = default_routes(&chips);
    let im = images.arm.as_ref().expect("ARM images");
    let mut boot_error = None;
    let arm = Arm0::boot_with(&im.code, &im.sram, im.eeprom.as_deref(), |m| {
        boot_error = effect.prepare_boot(m, &images).err();
    })
    .unwrap();
    assert_eq!(boot_error, None);
    let mut boot = parse_boot_log(&std::fs::read_to_string(d.join("arm/boot_log.jsonl")).unwrap());
    boot.push(master_volume_message(127));
    let arm: Box<dyn ArmHost> = Box::new(BootLogArm::new(effect.wrap(arm), boot));
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact).unwrap();
    e.record_messages();
    let (mut host, mut eng) = link(64);
    let note = |on: bool| {
        if on {
            LleEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            }
        } else {
            LleEvent::NoteOff {
                channel: 0,
                note: 60,
                velocity: 0,
            }
        }
    };
    for tick in 0..TICKS {
        if tick == KEY_ON || tick == KEY_OFF {
            assert!(host.events.push(note(tick == KEY_ON)));
        }
        e.drain(&mut eng.events);
        e.step().unwrap();
    }
    assert_eq!(e.msg_log_dropped, 0);
    let fx1 = e.node_names().iter().position(|n| n == "fx1").expect("fx1");
    let reverb_stages = e
        .msg_log
        .iter()
        .flatten()
        .filter(|m| m.node == fx1 && matches!(m.value, 0x12_0FDB | 0x12_11C1))
        .count();
    Run {
        left: e.host().left.clone(),
        right: e.host().right.clone(),
        pno1: e
            .digest_parts()
            .nodes
            .iter()
            .find(|(n, _)| n == "pno1")
            .expect("pno1")
            .1,
        reverb_stages,
    }
}

#[test]
fn a_reverb_in_fx_core1_adds_a_tail_and_leaves_the_tone_chip_as_it_was() {
    let Some(d) = dir() else {
        eprintln!("SKIPPED: NS4_LLE_DIR unset or incomplete (see the module docs)");
        return;
    };
    let dry = run(&d, FxEffect { reverb_type: None });
    let wet = run(
        &d,
        FxEffect {
            reverb_type: Some(3),
        },
    );
    let mut db = vec![];
    for (name, w) in [("note", NOTE), ("tail", TAIL), ("late", LATE)] {
        let (a, b) = (
            rms_db(&dry.left, &dry.right, w),
            rms_db(&wet.left, &wet.right, w),
        );
        eprintln!(
            "{name} {:.2}-{:.2} s: dry {a:.1} dB, wet {b:.1} dB, wet-dry {:+.1} dB",
            w.0,
            w.1,
            b - a
        );
        db.push(b - a);
    }
    eprintln!(
        "reverb stage words to FX core 1: dry {}, wet {}",
        dry.reverb_stages, wet.reverb_stages
    );
    assert_eq!((dry.reverb_stages, wet.reverb_stages), (0, 5));
    assert_eq!(
        dry.pno1, wet.pno1,
        "the edit leaves the tone chip as it was"
    );
    assert!(
        db[0].abs() < 0.5,
        "the held note keeps its level: {}",
        db[0]
    );
    assert!(db[1] > 6.0, "a tail after the key: {}", db[1]);
    assert!(db[2] > 6.0, "and later: {}", db[2]);
}
