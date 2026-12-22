//! The firmware world: ARM0 and the DSP images of `load.rs` read from the directory named by
//! `NS4_LLE_DIR` (D20, D128: nothing is embedded, nothing is committed). Without the variable
//! every firmware-gated test says so and returns.

mod env;
mod fingerprint;

pub use env::{
    fx_amp_from_env, fx_install_from_env, panel_from_env, parse_panel, parse_smp_no_bus_tap,
    parse_smp_pace, smp_no_bus_tap_from_env, smp_pace_from_env,
};

use self::env::fx_install;
use super::scenario::{Scenario, SCENARIOS};
use super::world::{Built, World};
use crate::arm::{Arm0, ArmHost};
use crate::fx_install_at::FxInstallAt;
use crate::irq_delay::AGE_PER_TICK;
use crate::load::{
    default_routes, master_volume_message, parse_boot_log, periph_for, read_dir, BootLogArm,
    Images, SLOTS,
};
use crate::piano_bind_at::PianoBindAtArm;
use crate::sample_bind_at::{BindAtArm, IRQ_TICK_STEP};
use crate::sample_pcm::{ring_pcm, stream_words};
use crate::tier_chips::{build_tiered_chips, TieredChips};
use crate::tiers::SharcTier;
use nord_core::lle_io::LleEvent;
use nord_sharc::runner::audio_bus::BusNode;
use nord_sharc::runner::audio_bus_node::{CoreNode, OutTap};
use nord_sharc::runner::audio_bus_sy::SyNode;
use nord_sharc::runner::live_bus::BusTap;
use nord_sharc::runner::live_presets::{boot_core, preset_named};
use nord_sharc::runner::live_sy::SyModel;
use nord_sharc::runner::lle_system::{tone_tap, FX_EVERY, FX_FRAMES};
use nord_sharc::runner::pass_sched::{Engine, PassJob};
use nord_sharc::runner::pcm_feed::PcmFeed;
use nord_sharc::runner::sy_rate::{sy_isrs, SMP_ISRS_PER_PASS};
use std::path::{Path, PathBuf};

/// Environment variable naming the image directory.
pub const DIR_ENV: &str = "NS4_LLE_DIR";

/// The directory of images, if the environment names one.
pub fn dir_from_env() -> Option<PathBuf> {
    std::env::var_os(DIR_ENV).map(PathBuf::from)
}

/// The recorded ARM boot stream inside the image directory (`tools/arm_bulk_tables.py capture
/// --out DIR`), the same file `lle_engine_run --boot-log` reads.
pub const BOOT_LOG_FILE: &str = "boot_log.jsonl";

/// The note `sy-key` plays.
pub const NOTE: u8 = 60;
/// Logical flash word of the first stream word the ARM names for the golden `sy-key` note: page 12,
/// position `0x2C60`, the `DM(0x9240A / 0x9240B)` pair of the voice setup (`PAGE_DATA` words per
/// page). EMPIRICAL: the ARM's own messages, `tests/sy_bank_pages.rs`.
pub const CHAIN_STREAM_START: u32 = 12 * nord_sharc::core::periph::epchain::PAGE_DATA + 0x2C60;

/// The external image for `AudioBus::set_chain_stream` (`SyNode`): [`CHAIN_BLOCK_OFFSET`] zero
/// words followed by the packed stream, from [`CHAIN_STREAM_START`] on.
pub fn chain_image(stream: &[u32]) -> Vec<u32> {
    let mut v = vec![0; CHAIN_BLOCK_OFFSET as usize];
    v.extend_from_slice(stream);
    v
}
/// Words the SY's read pointer starts into the first staging slot: `DM(0x92413)` = 7 from the ARM
/// note-on messages (`tests/sy_unpacker.rs`, `golden-audio.md` s20).
pub const CHAIN_BLOCK_OFFSET: u32 = 7;
pub const RING_C0: f32 = f32::from_bits(0x3f12_8f5c);
pub const RING_C1: f32 = f32::from_bits(0xbeda_e148);
pub const SAMPLE_BIND_TICK: u64 = 200;
/// Piano bind tick as bytes, for the fingerprint of a scenario with a piano.
pub(super) const PIANO_TICK_BYTES: [u8; 8] = PIANO_BIND_TICK.to_le_bytes();
/// Bind tick, interrupt tick step and tick word counts per engine tick as bytes, for the
/// fingerprint of a scenario with a sample.
pub(super) const STAND_IN_TIMES: [u8; 24] = {
    let parts = [
        SAMPLE_BIND_TICK.to_le_bytes(),
        IRQ_TICK_STEP.to_le_bytes(),
        (AGE_PER_TICK as u64).to_le_bytes(),
    ];
    let mut out = [0u8; 24];
    let mut i = 0;
    while i < 24 {
        out[i] = parts[i / 8][i % 8];
        i += 1;
    }
    out
};

/// ARM tick at which the stand-in piano is served and selected (`PianoBindAtArm`). ASSUMED: the
/// same tick as the sample bind (`golden-audio.md` s17).
pub const PIANO_BIND_TICK: u64 = 200;

/// Where the SMP chip of a piano scenario is read: the layer A bus pair `DM(0x9404E)`, integer
/// words times `2^-29`, in place of the post stage ring (`smp-bus-tap.md`, `golden-audio.md` s17).
pub const SMP_BUS_TAP: BusTap = BusTap {
    addr: 0x9_404E,
    float: false,
};

/// MIDI-style level (0..=127) of the volume event the golden harness sends.
pub const MASTER_VOLUME: u8 = 127;

/// Images read once; every run boots a fresh copy.
pub struct FirmwareWorld {
    dir: PathBuf,
    pub(super) images: Images,
    pub(super) boot_log: Option<Vec<u8>>,
    /// `NS4_LLE_TEMPO_BPM` (`golden::tempo`), sent after the boot stream.
    pub(super) tempo_bpm: Option<f64>,
    eeproms: Vec<(&'static str, Vec<u8>)>,
    samples: Vec<(&'static str, Vec<u8>)>,
    pianos: Vec<(&'static str, Vec<u8>)>,
}

impl FirmwareWorld {
    /// Reads `dir`. `Err` when there is no ARM image or no DSP image to drive (nothing to run).
    pub fn open(dir: &Path) -> Result<Self, String> {
        let images = read_dir(dir)?;
        if images.arm.is_none() || images.chips.is_empty() {
            return Err(format!(
                "{}: needs arm/bank0_CODE.bin, arm/bank0_SRAM.bin and at least one DSP image ({} files missing)",
                dir.display(),
                images.missing.len()
            ));
        }
        let tempo_bpm =
            super::tempo::parse(std::env::var(super::tempo::TEMPO_ENV).ok().as_deref())?;
        Ok(Self {
            tempo_bpm,
            dir: dir.into(),
            images,
            boot_log: std::fs::read(dir.join(BOOT_LOG_FILE)).ok(),
            eeproms: SCENARIOS
                .iter()
                .filter_map(|s| s.eeprom)
                .filter_map(|f| Some((f, std::fs::read(dir.join("arm").join(f)).ok()?)))
                .collect(),
            samples: SCENARIOS
                .iter()
                .filter_map(|s| s.sample)
                .filter_map(|f| Some((f, std::fs::read(dir.join("arm").join(f)).ok()?)))
                .collect(),
            pianos: SCENARIOS
                .iter()
                .filter_map(|s| s.piano)
                .filter_map(|f| Some((f, std::fs::read(dir.join("arm").join(f)).ok()?)))
                .collect(),
        })
    }

    pub(super) fn eeprom_for(&self, sc: &Scenario) -> Option<(&str, &[u8])> {
        let own = sc
            .eeprom
            .and_then(|f| self.eeproms.iter().find(|(n, _)| *n == f));
        match own {
            Some((n, b)) => Some((n, b)),
            None => self
                .images
                .arm
                .as_ref()
                .and_then(|a| a.eeprom.as_deref())
                .map(|b| ("arm/eeprom.bin", b)),
        }
    }

    pub(super) fn sample_for(&self, sc: &Scenario) -> Option<&[u8]> {
        let f = sc.sample?;
        self.samples
            .iter()
            .find(|(n, _)| *n == f)
            .map(|(_, b)| &b[..])
    }

    pub(super) fn piano_for(&self, sc: &Scenario) -> Option<&[u8]> {
        let f = sc.piano?;
        self.pianos
            .iter()
            .find(|(n, _)| *n == f)
            .map(|(_, b)| &b[..])
    }

    /// The boot messages of `DIR/boot_log.jsonl` (empty without the file).
    pub fn boot_messages(&self) -> Vec<nord_arm::machine::system::Message> {
        self.boot_log
            .as_deref()
            .map(|b| parse_boot_log(&String::from_utf8_lossy(b)))
            .unwrap_or_default()
    }

    /// What the ARM host hands to the engine on the first tick: the boot stream, then the volume
    /// event (`master_volume_message`, `lle4-live-audio.md` s1).
    pub fn arm_messages(&self) -> Vec<nord_arm::machine::system::Message> {
        let mut m = self.boot_messages();
        m.extend(self.tempo_bpm.map(super::tempo::message));
        m.push(master_volume_message(MASTER_VOLUME));
        m
    }

    pub(super) fn chips(&self, sc: &Scenario) -> Vec<(usize, &Vec<u8>)> {
        let wanted = |i: &usize| sc.loads(SLOTS[*i].5);
        self.images
            .chips
            .iter()
            .filter(|(i, _)| wanted(i))
            .map(|(i, b)| (*i, b))
            .collect()
    }

    fn subset(&self, sc: &Scenario) -> Images {
        Images {
            arm: None,
            chips: self
                .chips(sc)
                .into_iter()
                .map(|(i, b)| (i, b.clone()))
                .collect(),
            missing: Vec::new(),
        }
    }

    /// [`World::build`] with the ASSUMED pitch entry stand-in (`BindAtArm::with_pitch_entry`) on
    /// or off.
    pub fn build_with(&self, sc: &Scenario, pitch_entry: bool) -> Result<Built, String> {
        self.build_opts(sc, pitch_entry, false)
    }

    /// [`Self::build_with`] with the stream path (`docs/research/golden-audio.md` s18, s19).
    pub fn build_chain_stream(&self, sc: &Scenario) -> Result<Built, String> {
        self.build_opts(sc, true, true)
    }

    fn build_opts(
        &self,
        sc: &Scenario,
        pitch_entry: bool,
        chain_stream: bool,
    ) -> Result<Built, String> {
        let a = self.images.arm.as_ref().ok_or("no ARM images")?;
        let eeprom = self.eeprom_for(sc).map(|(_, b)| b);
        let flash = crate::library_flash::path_from_env();
        let pools = crate::boot_pools::enabled();
        let arm = if pools || flash.is_some() {
            // opt-in: the pump constructor reads its pool sizes from the DSP images
            // (`NS4_LLE_BOOT_POOLS`), and the flash serves the `.ns4b` library
            // (`NS4_LLE_FLASH_IMAGE`)
            let dm = pools.then(|| crate::boot_pools::pool_dm(&self.images));
            let mut flash_err = None;
            let arm = Arm0::boot_with(&a.code, &a.sram, eeprom, |m| {
                if let Some(dm) = dm {
                    crate::boot_pools::install(m, dm);
                }
                if let Some(p) = &flash {
                    match crate::library_flash::install(m, p) {
                        Ok(line) => eprintln!("{line}"),
                        Err(e) => flash_err = Some(e),
                    }
                }
            })?;
            // a library that cannot be served is an error, never a silent boot with zeros
            if let Some(e) = flash_err {
                return Err(format!("{}: {e}", crate::library_flash::ENV));
            }
            arm
        } else {
            Arm0::boot(&a.code, &a.sram, eeprom)?
        };
        let mut chips: TieredChips = build_tiered_chips(&self.subset(sc), SharcTier::Interp)?;
        if let Some(sample) = self.sample_for(sc) {
            let pcm = ring_pcm(sample, NOTE, 100, RING_C0, RING_C1)?;
            let words = stream_words(sample, NOTE, 100)?;
            for c in chips.chips.iter_mut().filter(|c| c.name == "sy") {
                if chain_stream {
                    c.node
                        .set_chain_stream(CHAIN_STREAM_START, &chain_image(&words));
                } else {
                    c.node.set_pcm_feeds(vec![PcmFeed::new(0, pcm.clone())]);
                }
            }
        }
        if self.piano_for(sc).is_some() {
            let use_tap = !smp_no_bus_tap_from_env();
            for c in chips.chips.iter_mut().filter(|c| c.name == "smp") {
                if use_tap {
                    c.node.set_bus_tap(SMP_BUS_TAP);
                }
                if let Some((at, n)) = smp_pace_from_env() {
                    c.node.set_pace_after(at, n);
                }
            }
        }
        let routes = default_routes(&chips.chips);
        // with the voice cores' link the firmware's own entry reaches the SY
        let pitch_entry = pitch_entry && !crate::sy_pitch::links(&mut chips.chips);
        let arm: Box<dyn ArmHost> = match self.sample_for(sc) {
            Some(sample) => {
                let mut arm =
                    BindAtArm::new(arm, sample.to_vec(), SAMPLE_BIND_TICK).with_irq_delay();
                if pitch_entry {
                    arm = arm.with_pitch_entry();
                }
                match fx_install_from_env() {
                    Some((at, every)) => Box::new(BootLogArm::new(
                        fx_install(FxInstallAt::new(arm, at, every)),
                        self.arm_messages(),
                    )),
                    None => Box::new(BootLogArm::new(arm, self.arm_messages())),
                }
            }
            None => match self.piano_for(sc) {
                Some(npno) => {
                    let arm: Box<dyn ArmHost> = match fx_install_from_env() {
                        Some((at, every)) => Box::new(fx_install(FxInstallAt::new(arm, at, every))),
                        None => Box::new(arm),
                    };
                    let arm = PianoBindAtArm::new(arm, npno.to_vec(), PIANO_BIND_TICK);
                    Box::new(BootLogArm::new(arm, self.arm_messages()))
                }
                None => match fx_install_from_env() {
                    Some((at, every)) => Box::new(BootLogArm::new(
                        fx_install(FxInstallAt::new(arm, at, every)),
                        self.arm_messages(),
                    )),
                    None => Box::new(BootLogArm::new(arm, self.arm_messages())),
                },
            },
        };
        Ok(Built { arm, chips, routes })
    }
}

impl World for FirmwareWorld {
    fn events(&self, sc: &Scenario, ticks: u64) -> Vec<(u64, LleEvent)> {
        let mut v = sc.events(ticks);
        v.extend(panel_from_env());
        v.sort_by_key(|e| e.0);
        v
    }

    fn label(&self) -> String {
        self.dir.display().to_string()
    }

    fn fingerprint(&self, sc: &Scenario) -> u64 {
        // Golden worlds always use Arm0::boot (independent of NS4_LLE_BOOT_PORTS), so boot_ports is false.
        self.fingerprint_with_flags(
            sc,
            nord_sharc::runner::lle_system::sy_layers_enabled(),
            false,
            crate::golden::synth_tap::enabled(),
            crate::golden::master_clock::enabled(),
        )
    }

    fn synth_tap(&self) -> bool {
        crate::golden::synth_tap::enabled()
    }

    fn master_clock(&self) -> bool {
        crate::golden::master_clock::enabled()
    }

    fn build(&self, sc: &Scenario) -> Result<Built, String> {
        self.build_with(sc, true)
    }

    fn smp_flash(&self, sc: &Scenario) -> Option<Vec<u8>> {
        self.piano_for(sc).map(<[u8]>::to_vec)
    }

    fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
        self.chips(sc)
            .into_iter()
            .map(|(i, data)| {
                let (_, _, _, _, preset, name) = SLOTS[i];
                let p = preset_named(preset).ok_or_else(|| format!("no preset {preset}"))?;
                let core =
                    boot_core(data, &p, &periph_for(preset)).map_err(|e| format!("{name}: {e}"))?;
                if p.sy {
                    let mut model = if p.smp {
                        SyModel::smp(SMP_ISRS_PER_PASS)
                    } else {
                        SyModel::new(sy_isrs())
                    }
                    .live();
                    if p.smp && self.piano_for(sc).is_some() {
                        if !smp_no_bus_tap_from_env() {
                            model.bus_tap = Some(SMP_BUS_TAP);
                        }
                        if let Some((at, n)) = smp_pace_from_env() {
                            model = model.with_pace_after(at, n);
                        }
                    }
                    if !p.smp {
                        if let Some(sample) = self.sample_for(sc) {
                            let pcm = ring_pcm(sample, NOTE, 100, RING_C0, RING_C1)?;
                            model.pcm_feeds.push(PcmFeed::new(0, pcm));
                        }
                    }
                    return Ok(Box::new(SyNode::new(name, core, model, vec![], 1))
                        as Box<dyn BusNode + Send>);
                }
                let job = PassJob::from_preset(name, core, &p, vec![], Engine::Interp);
                Ok(Box::new(match p.fx {
                    Some(fx) => CoreNode::new(
                        job,
                        Some((fx.input_base, FX_FRAMES)),
                        OutTap::of_fx(&fx),
                        FX_EVERY,
                    ),
                    None => CoreNode::new(job, None, tone_tap(), 1),
                }) as Box<dyn BusNode + Send>)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_image_puts_the_first_block_where_the_read_pointer_starts() {
        let img = chain_image(&[0xB8_0027, 1, 2]);
        assert_eq!(img.len(), CHAIN_BLOCK_OFFSET as usize + 3);
        assert!(img[..CHAIN_BLOCK_OFFSET as usize].iter().all(|&w| w == 0));
        assert_eq!(img[CHAIN_BLOCK_OFFSET as usize], 0xB8_0027);
    }

    #[test]
    fn a_directory_without_images_is_refused_with_a_reason() {
        let dir = std::env::temp_dir().join(format!("nord_lle_fw_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let e = FirmwareWorld::open(&dir).err().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            e.contains("bank0_CODE.bin") && e.contains("files missing"),
            "{e}"
        );
        assert!(FirmwareWorld::open(Path::new("/definitely/not/here")).is_err());
    }

    #[test]
    fn the_environment_names_the_directory() {
        assert_eq!(DIR_ENV, "NS4_LLE_DIR");
        assert_eq!(
            dir_from_env().is_some(),
            std::env::var_os(DIR_ENV).is_some()
        );
    }
}
