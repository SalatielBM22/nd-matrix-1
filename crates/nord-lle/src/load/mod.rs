//! Images from a user-provided directory, read at run time (D20, D128: nothing is embedded).
//!
//! ```text
//! DIR/arm/bank0_CODE.bin  bank0_SRAM.bin  [eeprom.bin]     ARM0 (OS update, `target/fw_unpacked`)
//! DIR/FX/core1_sram.bin   core2_sram.bin                    FX Core1 / Core2   (presets fx1, fx2)
//! DIR/PNO/core1_sram.bin                                    PNO core 1         (preset pno)
//! DIR/PNO/core2_sram.bin                                    PNO core 2         (preset org)
//! DIR/ORG/core2_sram.bin                                    ORG core 2         (preset org)
//! DIR/SY/core1_sram.bin                                     SY1SY2             (preset sy)
//! DIR/SMP/core1_sram.bin                                    SMP                (preset smp)
//! ```
//! The flat SRAM images come from `tools/ns4_dsp_ldr.py IMG --sram DIR/<chip>`. A missing file is
//! not an error: the slot is left out and named in [`Images::missing`]. ASSUMED: the file names
//! of the SY and SMP slots (only the PNO, ORG Core2 names are documented in
//! `docs/research/org-system-run.md`).

mod boot_log;

pub use boot_log::{master_volume_message, parse_boot_log, BootLogArm};

use crate::engine::ChipNode;
use nord_sharc::runner::audio_bus::{Dest, Route};
use nord_sharc::runner::audio_bus_node::SMP_FX_PORT;
use nord_sharc::runner::live_presets::{boot_core, preset_named};
use nord_sharc::runner::lle_system::wrap_node;
use nord_sharc::runner::pass_sched::Engine;
use nord_sharc::runner::periph_run::PeriphOpts;
use std::path::Path;

/// `(comm, core, chip directory, file, preset, node name)` of every DSP slot. ORG core 1 runs under
/// its own preset `org1` (`live_presets::org1_preset`): under `org` it never returns to a poll loop.
pub const SLOTS: [(u8, u8, &str, &str, &str, &str); 8] = [
    (1, 1, "PNO", "core1_sram.bin", "pno", "pno1"),
    (1, 2, "PNO", "core2_sram.bin", "org", "pno2"),
    (2, 1, "ORG", "core1_sram.bin", "org1", "org1"),
    (2, 2, "ORG", "core2_sram.bin", "org", "org2"),
    (3, 0, "SY", "core1_sram.bin", "sy", "sy"),
    (4, 0, "SMP", "core1_sram.bin", "smp", "smp"),
    (0, 1, "FX", "core1_sram.bin", "fx1", "fx1"),
    (0, 2, "FX", "core2_sram.bin", "fx2", "fx2"),
];

/// The ARM0 firmware files.
pub struct ArmImages {
    pub code: Vec<u8>,
    pub sram: Vec<u8>,
    pub eeprom: Option<Vec<u8>>,
}

/// Everything read from a directory.
pub struct Images {
    pub arm: Option<ArmImages>,
    /// `(slot index into SLOTS, flat SRAM bytes)`.
    pub chips: Vec<(usize, Vec<u8>)>,
    /// Paths that were not there.
    pub missing: Vec<String>,
}

fn read_opt(p: &Path, missing: &mut Vec<String>) -> Option<Vec<u8>> {
    match std::fs::read(p) {
        Ok(b) => Some(b),
        Err(_) => {
            missing.push(p.display().to_string());
            None
        }
    }
}

/// Reads whatever of the layout exists under `dir`; fails only when `dir` is not a directory.
pub fn read_dir(dir: &Path) -> Result<Images, String> {
    if !dir.is_dir() {
        return Err(format!("{}: not a directory", dir.display()));
    }
    let mut missing = Vec::new();
    let a = dir.join("arm");
    let arm = match (
        read_opt(&a.join("bank0_CODE.bin"), &mut missing),
        read_opt(&a.join("bank0_SRAM.bin"), &mut missing),
    ) {
        (Some(code), Some(sram)) => Some(ArmImages {
            code,
            sram,
            eeprom: std::fs::read(a.join("eeprom.bin")).ok(),
        }),
        _ => None,
    };
    let mut chips = Vec::new();
    for (i, s) in SLOTS.iter().enumerate() {
        if let Some(b) = read_opt(&dir.join(s.2).join(s.3), &mut missing) {
            chips.push((i, b));
        }
    }
    Ok(Images {
        arm,
        chips,
        missing,
    })
}

/// Opt-in env var enabling the SHARC+ FIR0 accelerator on PNO core 1 (`core::periph::fir_accel`).
pub const FIR_ACCEL_ENV: &str = "NS4_LLE_FIR_ACCEL";

/// Whether an env var string enables an opt-in LLE feature (default off).
pub fn fir_accel_enabled_value(val: Option<&str>) -> bool {
    matches!(
        val.map(str::trim),
        Some("1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON")
    )
}

/// Peripheral models a preset needs when the ARM drives it (`arm_dsp_live.py` flags: `--epdma` on
/// the tone chips, which would otherwise fault on `DM(0x3E021)`, `org-system-run.md` s1; the
/// external-port chain on SMP for the page refill, `smp-page-refill.md`). ASSUMED for FX and SY:
/// none needed (not checked against a live run).
pub fn periph_for(preset: &str) -> PeriphOpts {
    PeriphOpts {
        epdma: matches!(preset, "pno" | "org" | "org1"),
        epchain: preset == "smp",
        fir_accel: preset == "pno"
            && fir_accel_enabled_value(std::env::var(FIR_ACCEL_ENV).ok().as_deref()),
        // FX, PNO and ORG run on an ADSP-2157x (SHARC+); SY1SY2 and SMP on an ADSP-21489
        sharc_plus: !matches!(preset, "sy" | "smp"),
        ..PeriphOpts::default()
    }
}

/// Boots every loaded DSP image under its preset and wraps it as a bus node.
pub fn build_chips(images: &Images) -> Result<Vec<ChipNode>, String> {
    images
        .chips
        .iter()
        .map(|(i, data)| {
            let (comm, core, _, _, preset, name) = SLOTS[*i];
            let p = preset_named(preset).ok_or_else(|| format!("no preset {preset}"))?;
            let c = boot_core(data, &p, &periph_for(preset)).map_err(|e| format!("{name}: {e}"))?;
            let node = wrap_node(name, c, &p, vec![], Engine::Interp)?;
            Ok(ChipNode {
                comm,
                core,
                name: name.into(),
                node,
            })
        })
        .collect()
}

/// Default audio wiring: every source chip (`pno1 pno2 org1 org2 sy smp`) into `fx1`, `fx1` into
/// `fx2`, **`fx1` and `fx2` both to the host**. Without both FX cores the sources go straight to
/// the host.
///
/// ASSUMED: SMP enters FX1 through its own SPORT3B port ([`SMP_FX_PORT`]) while PNO/ORG use the 2D
/// input blocks, as `piano-receiver-scale.md` s1 describes the firmware's receive code; the
/// topology is not measured, and it applies to every program. ASSUMED: which tone chip
/// feeds which FX input and that Core1 feeds Core2 (nothing in the repository fixes the board
/// topology). EMPIRICAL (`docs/research/lle4-live-audio.md`, run
/// 2026-11-28): with the ARM boot stream and a volume event, FX Core1 passes the organ signal
/// (peak 0.1358 in, 0.0206 out: the master word 0.1866 of `piano-receiver-scale.md` times the two
/// per-bus words 0.25 x 3.25 of the synth layer A bus, `fx1-stage-gains.md`; the organ lane lands
/// on that bus only because of this wiring: with `--fx-routing firmware` it takes the ungated strip
/// word `+0x68` at unity, `docs/research/organ-fx1-bus.md`) while FX Core2 stays silent (its stage
/// chain is the null stub and its output pointer is the DMA view `0x0A0B00C8`). With the old wiring
/// (`fx2` only to the host) the host could therefore never be audible, so `fx1` is tapped too; if
/// FX Core2 later carries signal its output adds on the host, which is ASSUMED to be right.
pub fn default_routes(chips: &[ChipNode]) -> Vec<Route> {
    let at = |n: &str| chips.iter().position(|c| c.name == n);
    let all_sources: Vec<usize> = ["pno1", "pno2", "org1", "org2", "sy", "smp"]
        .iter()
        .filter_map(|n| at(n))
        .collect();
    let sources: Vec<usize> = ["pno1", "pno2", "org1", "org2", "sy"]
        .iter()
        .filter_map(|n| at(n))
        .collect();
    let route = |from, to, gain| Route { from, to, gain };
    match (at("fx1"), at("fx2")) {
        (Some(f1), Some(f2)) => sources
            .iter()
            .map(|&s| route(s, Dest::Node(f1), 1.0))
            .chain(at("smp").map(|smp| {
                route(
                    smp,
                    Dest::NodePort {
                        node: f1,
                        port: SMP_FX_PORT,
                    },
                    1.0,
                )
            }))
            .chain([
                route(f1, Dest::Node(f2), 1.0),
                route(f1, Dest::Host, 1.0),
                route(f2, Dest::Host, 1.0),
            ])
            .collect(),
        _ => all_sources
            .iter()
            .map(|&s| route(s, Dest::Host, 1.0))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_sharc::runner::audio_bus::BusNode;

    struct Dummy;
    impl BusNode for Dummy {
        fn in_frames(&self) -> usize {
            0
        }
        fn run_pass(&mut self, _: &[[f32; 2]]) -> Result<Vec<[f32; 2]>, String> {
            Ok(vec![])
        }
    }

    fn chip(name: &str) -> ChipNode {
        ChipNode {
            comm: 9,
            core: 0,
            name: name.into(),
            node: Box::new(Dummy),
        }
    }

    #[test]
    fn a_missing_directory_is_an_error_and_missing_files_are_listed() {
        assert!(read_dir(Path::new("/definitely/not/here")).is_err());
        let dir = std::env::temp_dir().join(format!("nord_lle_load_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("PNO")).unwrap();
        std::fs::write(dir.join("PNO/core1_sram.bin"), [1u8, 2, 3]).unwrap();
        let im = read_dir(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(im.arm.is_none());
        assert_eq!(im.chips.len(), 1);
        assert_eq!(SLOTS[im.chips[0].0].5, "pno1");
        assert_eq!(
            im.missing.len(),
            9,
            "2 ARM files and 7 other chip files: {:?}",
            im.missing
        );
    }

    #[test]
    fn tone_chips_get_the_epdma_model_and_smp_the_chain() {
        assert!(periph_for("org").epdma && periph_for("pno").epdma && periph_for("org1").epdma);
        assert!(periph_for("smp").epchain && !periph_for("smp").epdma);
        assert!(!fir_accel_enabled_value(None) && !fir_accel_enabled_value(Some("0")));
        assert!(fir_accel_enabled_value(Some("1")) && fir_accel_enabled_value(Some(" true ")));
        assert_eq!(
            periph_for("fx1"),
            PeriphOpts {
                sharc_plus: true,
                ..PeriphOpts::default()
            }
        );
    }

    #[test]
    fn fx_pno_and_org_run_as_sharc_plus_and_sy_and_smp_do_not() {
        for p in ["fx1", "fx2", "pno", "pno1", "org", "org1"] {
            assert!(periph_for(p).sharc_plus, "{p}");
        }
        assert!(!periph_for("sy").sharc_plus && !periph_for("smp").sharc_plus);
    }

    #[test]
    fn default_routes_chain_through_both_fx_cores_or_go_to_the_host() {
        let all: Vec<ChipNode> = ["pno1", "org2", "fx1", "fx2"].map(chip).into();
        let r = default_routes(&all);
        assert_eq!(
            r.len(),
            5,
            "2 sources into fx1, fx1 to fx2, fx1 and fx2 to the host"
        );
        assert_eq!((r[2].from, r[2].to), (2, Dest::Node(3)));
        assert_eq!((r[3].from, r[3].to), (2, Dest::Host));
        assert_eq!((r[4].from, r[4].to), (3, Dest::Host));
        let with_smp: Vec<ChipNode> = ["smp", "fx1", "fx2"].map(chip).into();
        let r = default_routes(&with_smp);
        assert_eq!(
            r[0].to,
            Dest::NodePort {
                node: 1,
                port: SMP_FX_PORT
            }
        );
        assert_eq!(r[1].to, Dest::Node(2));
        let no_fx: Vec<ChipNode> = ["pno1", "sy", "smp"].map(chip).into();
        let r = default_routes(&no_fx);
        assert!(r.iter().all(|x| x.to == Dest::Host) && r.len() == 3);
        assert!(default_routes(&[]).is_empty());
    }
}
