//! FX, PNO and ORG cores run as SHARC+ (`PeriphOpts::sharc_plus`, bean `ns4-zjtq`): the same
//! image booted with and without the flag and driven through the same passes gives the same
//! steps, pc, cycle count and data memory.
//!
//! Needs the user's own flat SRAM images (`NS4_LLE_DIR`, layout of `nord_lle::load`); an image
//! that is not there is skipped with a message, the test passes (D20, D128).
use nord_sharc::core::Core;
use nord_sharc::runner::live_presets::{boot_core, preset_named};
use nord_sharc::runner::pass_sched::{Engine, PassJob};
use nord_sharc::runner::periph_run::PeriphOpts;
use std::path::PathBuf;

/// FNV-1a over the data memory window the firmware uses.
fn dm_hash(c: &mut Core) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for a in 0x8_0000u32..0xC_0000 {
        h = (h ^ u64::from(c.dm_read(a).unwrap_or(0))).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// `(steps per pass, final pc, cycles, DM hash)` of `passes` passes of the image.
fn run(data: &[u8], preset: &str, plus: bool, passes: u32) -> (Vec<u64>, u32, u64, u64) {
    let p = preset_named(preset).expect("preset");
    let periph = PeriphOpts {
        epdma: matches!(preset, "pno" | "org" | "org1"),
        sharc_plus: plus,
        ..PeriphOpts::default()
    };
    let core = boot_core(data, &p, &periph).expect("boots");
    assert_eq!(core.sharc_plus, plus);
    let mut job = PassJob::from_preset("t", core, &p, vec![], Engine::Interp);
    let (mut next, mut steps) = (0, Vec::new());
    for n in 0..passes {
        job.before_pass(n, &mut next).expect("before_pass");
        let (s, ok) = job.run_pass();
        assert!(ok, "pass {n} did not return to the poll loop");
        steps.push(s);
    }
    let h = dm_hash(&mut job.core);
    (steps, job.core.pc, job.core.cycles(), h)
}

#[test]
fn sharc_plus_does_not_change_what_the_real_images_do() {
    let Some(dir) = std::env::var_os("NS4_LLE_DIR").map(PathBuf::from) else {
        eprintln!("skipped: NS4_LLE_DIR is not set (local firmware images, never in git)");
        return;
    };
    for (file, preset) in [
        ("PNO/core1_sram.bin", "pno"),
        ("PNO/core2_sram.bin", "org"),
        ("ORG/core2_sram.bin", "org"),
        ("FX/core1_sram.bin", "fx1"),
        ("FX/core2_sram.bin", "fx2"),
    ] {
        let Ok(data) = std::fs::read(dir.join(file)) else {
            eprintln!("skipped: {file} is not readable");
            continue;
        };
        let (plain, plus) = (run(&data, preset, false, 12), run(&data, preset, true, 12));
        eprintln!("{file}: plain {plain:?} plus {plus:?}");
        assert_eq!(plain, plus, "{file} differs as SHARC+");
    }
}
