//! The real firmware passes in lockstep: ORG Core2 and PNO Core2, interpreter against uop engine.
//!
//! OWNER: W3-FUZZ. Reads the user's own flat SRAM images at run time (D20, D128: nothing is
//! embedded or committed) from the directory in [`FIRMWARE_ENV`]; a missing directory or file is a
//! `Skipped` with the name of what is missing, never a failure and never `#[ignore]`.
//!
//! | Slot | File | Preset | Load |
//! |---|---|---|---|
//! | ORG Core2 | `ORG/core2_sram.bin` | `org` (entry `0x125C88`, poll loop `0x125DDF`) | eight voices, pass 0 |
//! | PNO Core2 | `PNO/core2_sram.bin` | `org` (same loader, idle-state pass) | none |
//!
//! Per slot two cores are booted by `boot_core` (100,000 interpreter steps, identical), one is
//! armed with the engine, and [`PASSES`] passes run through `lockstep_pass`: the interpreter
//! decides where each pass ends and the full strict state (`exact_diff`: registers, hidden float
//! state, sequencer, interrupt controller, SRAM, IOP, SDRAM window, devices) is compared every
//! `chunk` steps, so the engine is cut at a different uop boundary of every block it crosses.
//! After a pass that dirtied translated code, the engine core runs `uop_maintain` like the pass
//! loop. Notes: `docs/research/sharc-lle-realtime.md`.
use super::compare::exact_diff;
use super::lockstep::{lockstep_pass, Compared, Failure, Outcome, FIRMWARE_ENV};
use crate::core::uop::config::UopConfig;
use crate::core::Core;
use crate::runner::live_presets::{boot_core, preset_named, Preset};
use crate::runner::msg::{parse_msg, Msg};
use crate::runner::pass_sched::{Engine, PassJob};
use crate::runner::periph_run::PeriphOpts;
use crate::runner::uop_pass::arm_uop;
use std::path::Path;

/// Passes per slot. ASSUMED: pass 0 carries the load and the next ones the steady pass; four
/// cover both and keep the debug-profile run under a few seconds.
pub const PASSES: u32 = 4;

/// One firmware slot of the lockstep.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub name: &'static str,
    /// Path of the image below the firmware directory.
    pub file: &'static str,
    /// Name of the start-up preset (`live_presets::preset_named`).
    pub preset: &'static str,
    /// Deliver the eight-voice load before pass 0 (ORG only: the PNO image has no message script).
    pub voices: bool,
}

/// The slots, in order. VERIFIED: both boot and idle under the `org` preset
/// (`live_presets::org_preset`: ORG 16,575 idle passes, PNO core 2 2,441 of 2,441).
pub const SLOTS: [Slot; 2] = [
    Slot {
        name: "ORG Core2",
        file: "ORG/core2_sram.bin",
        preset: "org",
        voices: true,
    },
    Slot {
        name: "PNO Core2",
        file: "PNO/core2_sram.bin",
        preset: "org",
        voices: false,
    },
];

/// The eight-voice load of `uop_report::measure::real_org`: the poke proxy that writes the saw
/// stage address `0x1215fb` into the eight slot-table entries `0xc10b8 + k * 0x18`
/// (`docs/research/org-system-run.md`). EMPIRICAL: it makes the pass run the voice code.
fn voice_msgs() -> Vec<Msg> {
    (0..8)
        .map(|k| parse_msg(&format!("0:0x{:x}=0x1215fb", 0xc10b8 + k * 0x18)).expect("fixed text"))
        .collect()
}

/// Two jobs from one image: the interpreter job and the engine job, booted alike.
fn jobs(image: &[u8], slot: &Slot, preset: &Preset) -> Result<(PassJob, PassJob), String> {
    let msgs = if slot.voices {
        voice_msgs()
    } else {
        Vec::new()
    };
    let boot = || boot_core(image, preset, &PeriphOpts::default());
    let (a, b) = (boot()?, boot()?);
    let job =
        |core: Core, engine| PassJob::from_preset(slot.name, core, preset, msgs.clone(), engine);
    Ok((job(a, Engine::Interp), job(b, Engine::Uop)))
}

/// Runs [`PASSES`] passes of one image in lockstep; `cfg` is the engine configuration and
/// `tamper` runs on the armed engine core before the first pass (the mutant of the tests).
pub fn lockstep_image(
    image: &[u8],
    slot: &Slot,
    chunk: u64,
    cfg: UopConfig,
    tamper: impl FnOnce(&mut Core),
) -> Result<Compared, Failure> {
    let setup = |e: String| Failure::Setup(format!("{}: {e}", slot.name));
    let preset = preset_named(slot.preset).ok_or_else(|| setup("unknown preset".into()))?;
    let (mut ja, mut jb) = jobs(image, slot, &preset).map_err(setup)?;
    if let Some(d) = exact_diff(&ja.core, &jb.core) {
        return Err(setup(format!("the two boots differ: {d}")));
    }
    arm_uop(&mut jb.core, cfg, preset.idle_pc).map_err(|e| setup(e.to_string()))?;
    tamper(&mut jb.core);
    let mut done = Compared::default();
    let (mut na, mut nb) = (0, 0);
    for p in 0..PASSES {
        ja.before_pass(p, &mut na).map_err(setup)?;
        jb.before_pass(p, &mut nb).map_err(setup)?;
        jb.core.uop_begin_pass(preset.idle_pc);
        let end = lockstep_pass(&mut ja.core, &mut jb.core, &ja.cfg, chunk).map_err(|diff| {
            Failure::Diff {
                at: format!("{} pass {p} after {} steps", slot.name, done.steps),
                diff,
            }
        })?;
        if !end.idle {
            return Err(setup(format!(
                "pass {p} did not return to the poll loop: {end:?}"
            )));
        }
        if jb.core.uop_needs_maintenance() {
            jb.core.uop_maintain();
        }
        done.steps += end.steps;
        done.compares += end.compares;
        done.passes += 1;
    }
    let st = jb.core.uop_stats();
    done.fast_steps = st.steps_uop.saturating_sub(st.steps_interp_uop);
    Ok(done)
}

/// [`firmware_lockstep`] against an explicit directory (`None`: the variable is not set).
pub(super) fn run_in(dir: Option<&Path>, chunk: u64) -> Result<Outcome, Failure> {
    let Some(dir) = dir else {
        return Ok(Outcome::Skipped(format!(
            "{FIRMWARE_ENV} is not set (directory with ORG/core2_sram.bin and PNO/core2_sram.bin)"
        )));
    };
    let mut total = Compared::default();
    for slot in &SLOTS {
        let path = dir.join(slot.file);
        let Ok(image) = std::fs::read(&path) else {
            return Ok(Outcome::Skipped(format!(
                "{} is not readable ({} slot)",
                path.display(),
                slot.name
            )));
        };
        total.add(&lockstep_image(
            &image,
            slot,
            chunk,
            UopConfig::default(),
            |_| {},
        )?);
    }
    Ok(Outcome::Done(total))
}

/// Real-trace lockstep on the local firmware passes (ORG Core2, PNO Core2), compared every
/// `chunk` steps. `Skipped` without [`FIRMWARE_ENV`] or when an image is missing; a difference is
/// `Failure::Diff` (slot, pass, steps so far, first field), a broken setup (a boot that faults, a
/// pass that does not come back to the poll loop) is `Failure::Setup`.
pub fn firmware_lockstep(chunk: u64) -> Result<Outcome, Failure> {
    let dir = std::env::var_os(FIRMWARE_ENV).map(std::path::PathBuf::from);
    run_in(dir.as_deref(), chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slots_name_the_two_core2_images_and_a_preset_that_exists() {
        assert_eq!(
            SLOTS.map(|s| s.file),
            ["ORG/core2_sram.bin", "PNO/core2_sram.bin"]
        );
        for s in SLOTS {
            assert!(preset_named(s.preset).is_some(), "{}", s.name);
        }
        assert_eq!(voice_msgs().len(), 8);
        assert!(voice_msgs()
            .iter()
            .all(|m| m.pass == 0 && m.word2 == 0x1215fb));
    }

    #[test]
    fn a_directory_without_the_images_is_skipped_naming_the_file() {
        let dir = std::env::temp_dir().join("nord-uop-fw-absent");
        let Ok(Outcome::Skipped(why)) = run_in(Some(&dir), 64) else {
            panic!("ran on an absent directory");
        };
        assert!(why.contains("ORG/core2_sram.bin"), "{why}");
    }

    #[test]
    fn an_image_that_does_not_boot_is_an_error_not_a_pass() {
        // all zeros: the loader entry holds NOPs, the boot runs but no pass returns to the poll
        // loop, which is a broken setup and must say so instead of comparing nothing
        let image = vec![0u8; 4 << 20];
        let e = lockstep_image(&image, &SLOTS[0], 64, UopConfig::default(), |_| {}).unwrap_err();
        assert!(
            matches!(&e, Failure::Setup(m) if m.contains("ORG Core2")),
            "{e}"
        );
    }
}
