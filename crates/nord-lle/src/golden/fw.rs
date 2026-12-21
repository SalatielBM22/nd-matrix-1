//! The firmware world: ARM0 and the DSP images of `load.rs` read from the directory named by
//! `NS4_LLE_DIR` (D20, D128: nothing is embedded, nothing is committed). Without the variable
//! every firmware-gated test says so and returns.

use super::scenario::{Scenario, SCENARIOS};
use super::world::{fingerprint, Built, World};
use crate::arm::{Arm0, ArmHost};
use crate::fx_install_at::{FxInstallAt, HasMachine};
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
use nord_core::lle_io::{LleEvent, PanelEvent};
use nord_sharc::runner::audio_bus::BusNode;
use nord_sharc::runner::audio_bus_node::{CoreNode, OutTap};
use nord_sharc::runner::audio_bus_sy::SyNode;
use nord_sharc::runner::live_bus::BusTap;
use nord_sharc::runner::live_presets::{boot_core, preset_named};
use nord_sharc::runner::live_sy::SyModel;
use nord_sharc::runner::lle_system::{tone_tap, FX_EVERY, FX_FRAMES, SY_ISRS};
use nord_sharc::runner::pass_sched::{Engine, PassJob};
use nord_sharc::runner::pcm_feed::PcmFeed;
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

/// ARM tick at which the stand-in sample is bound: after the program load (the Python harness
/// binds after its load and idle phases) and before the note (tick 312 of a 2,500 tick run).
/// EMPIRICAL: binds at tick 0, 100, 200 and 300 give the same `sy posts=307 after-pass-2=17` and
/// the same silent digests (`golden-audio.md` s9); a bind after the note (400) gives 290.
/// The note `sy-key` plays and the tail coefficients the ARM sends for it in `rec + 0x20 / 0x21`
/// (`0x3f128f5c`, `0xbedae148`: the two words of the Python message log of the same program,
/// EMPIRICAL, and of this run's SY posts).
pub const NOTE: u8 = 60;
/// Logical flash word of the first stream word the ARM names for the golden `sy-key` note: page 12,
/// position `0x2C60`, the `DM(0x9240A / 0x9240B)` pair of the voice setup (`PAGE_DATA` words per
/// page). EMPIRICAL: the ARM's own messages, `tests/sy_bank_pages.rs` (they sit within 16 words of
/// the stroke's packed stream in the file image).
pub const CHAIN_STREAM_START: u32 = 12 * nord_sharc::core::periph::epchain::PAGE_DATA + 0x2C60;

/// The external image for `AudioBus::set_chain_stream` (`SyNode`): the
/// [`CHAIN_BLOCK_OFFSET`] words before the first block header (zeros, ASSUMED: the SY never reads
/// them as data, its pointer starts behind them) followed by the packed stream, from the ARM's
/// start word [`CHAIN_STREAM_START`] on.
pub fn chain_image(stream: &[u32]) -> Vec<u32> {
    let mut v = vec![0; CHAIN_BLOCK_OFFSET as usize];
    v.extend_from_slice(stream);
    v
}
/// Words the SY's read pointer starts into the first staging slot: `DM(0x92413)` = 7 from the ARM
/// note-on messages, and `rec + 0x1C = DM(rec + 0x2F) + DM(rec + 0x13)` at `pc 0x1C07D6` (`0x93FFE`).
/// The first block header is therefore the word **after** `CHAIN_STREAM_START + 7`, not the start
/// word itself. VERIFIED: with the stream at the start word the ring is not the decoded stroke; at
/// `+ 7` it equals it to 3e-11 for 100 chunks (`tests/sy_unpacker.rs`, `golden-audio.md` s20).
pub const CHAIN_BLOCK_OFFSET: u32 = 7;
pub const RING_C0: f32 = f32::from_bits(0x3f12_8f5c);
pub const RING_C1: f32 = f32::from_bits(0xbeda_e148);
pub const SAMPLE_BIND_TICK: u64 = 200;
/// Piano bind tick as bytes, for the fingerprint of a scenario with a piano.
const PIANO_TICK_BYTES: [u8; 8] = PIANO_BIND_TICK.to_le_bytes();
/// Bind tick, interrupt tick step and tick word counts per engine tick as bytes, for the
/// fingerprint of a scenario with a sample.
const STAND_IN_TIMES: [u8; 24] = {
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

/// ARM tick at which the stand-in piano is served and selected (`PianoBindAtArm`): after the
/// program load and before the note (tick 312 of a 2,500 tick run). ASSUMED: the same tick as the
/// sample bind; `lle_engine_run` binds at 900 by default; no sweep of the tick was run (`golden-audio.md` s17).
pub const PIANO_BIND_TICK: u64 = 200;

/// Where the SMP chip of a piano scenario is read: the layer A bus pair `DM(0x9404E)`, integer
/// words times `2^-29`, in place of the post stage ring. EMPIRICAL: the ring gate closes after
/// about 600 frames here (and 2,300 in the Python runs) while the voice goes on; the bus pair
/// holds the note (`smp-bus-tap.md` s1 and s4, checked on Astoria Grand and Gradient Whl: ring and
/// bus peaks agree while the ring is alive). ASSUMED: this is layer A of "Astoria Grand"; the word
/// that closes the gate (`DM(0xB2031)`, `0xB2032`) is not identified (OQ41), so this is a stand-in
/// for a model that keeps the gate open. `golden-audio.md` s17 has the trace.
pub const SMP_BUS_TAP: BusTap = BusTap {
    addr: 0x9_404E,
    float: false,
};

/// MIDI-style level (0..=127) of the volume event the golden harness sends.
pub const MASTER_VOLUME: u8 = 127;

/// Images read once; every run boots a fresh copy.
pub struct FirmwareWorld {
    dir: PathBuf,
    images: Images,
    /// Raw bytes of `DIR/boot_log.jsonl`, if the directory has one. The real boot writes its DSP
    /// messages (290 of them to SY) to ports the Rust `Arm0` installs only after the boot, so
    /// without this stream no chip is addressed by them (D265, `lle4-live-audio.md`).
    boot_log: Option<Vec<u8>>,
    /// `DIR/arm/<file>` of every scenario that names an EEPROM and has the file.
    eeproms: Vec<(&'static str, Vec<u8>)>,
    /// `DIR/arm/<file>` of every scenario that names a sample and has the file.
    samples: Vec<(&'static str, Vec<u8>)>,
    /// `DIR/arm/<file>` of every scenario that names a piano and has the file.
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
        Ok(Self {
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

    /// The EEPROM `sc` boots with: its own file when it names one and the directory has it, else
    /// the directory's default (`arm/eeprom.bin`).
    fn eeprom_for(&self, sc: &Scenario) -> Option<(&str, &[u8])> {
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

    /// The sample `sc` binds after the boot: its own file when it names one and the directory has
    /// it. `None` runs unbound (the SAMPLE layer stays empty, `golden-audio.md` s7).
    fn sample_for(&self, sc: &Scenario) -> Option<&[u8]> {
        let f = sc.sample?;
        self.samples
            .iter()
            .find(|(n, _)| *n == f)
            .map(|(_, b)| &b[..])
    }

    /// The piano `sc` binds after the boot: its own file when it names one and the directory has
    /// it. `None` runs unbound (the SMP gets no piano voice, `golden-audio.md` s7).
    fn piano_for(&self, sc: &Scenario) -> Option<&[u8]> {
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
    /// event. The firmware writes the FX Core1 master level word `DM(0xB6518)` only on a volume
    /// event (muted until then, FX output is exact zero for any input), and `Arm0` models no
    /// panel, so the harness sends the ARM's own message, as `tests/live_audio.rs` does.
    ///
    /// ASSUMED: full volume (127); the real level is a panel setting. VERIFIED: the word and the
    /// squared taper (`master_volume_message`, `lle4-live-audio.md` s1).
    pub fn arm_messages(&self) -> Vec<nord_arm::machine::system::Message> {
        let mut m = self.boot_messages();
        m.push(master_volume_message(MASTER_VOLUME));
        m
    }

    /// The slots of `sc` that have an image: `(slot index, bytes)`.
    fn chips(&self, sc: &Scenario) -> Vec<(usize, &Vec<u8>)> {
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
}

/// (organ `pno-key` / `fx-chain`, piano `smp-key`, sample `sy-key`): from engine tick `AT` on, every `EVERY` ticks. Unset or
/// (organ: `pno-key`, `fx-chain`): from engine tick `AT` on, every `EVERY` ticks. Unset or
/// malformed: off (D22 / D136).
pub fn fx_install_from_env() -> Option<(u64, u64)> {
    let v = std::env::var("NS4_LLE_FX_INSTALL").ok()?;
    let (a, e) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, e.trim().parse().ok()?))
}

/// Parses `AT,N` of `NS4_LLE_SMP_PACE`: burst delivery of the SMP's ARM pairs until its `AT`-th
/// FIFO feed, then `N` pairs per audio interrupt.
pub fn parse_smp_pace(v: &str) -> Option<(u64, usize)> {
    let (a, n) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, n.trim().parse().ok()?))
}

/// `NS4_LLE_SMP_PACE=AT,N` (opt-in, off by default) paces the SMP chip of a piano scenario after
/// the boot log: the burst delivery of D275 turns a key's start history into a runaway decode
/// (`docs/research/smp-voice-pitch.md` s2, D205), the pace restores the note (s24 of
/// `golden-audio.md`). Unset or malformed: off.
pub fn smp_pace_from_env() -> Option<(u64, usize)> {
    parse_smp_pace(&std::env::var("NS4_LLE_SMP_PACE").ok()?)
}

/// Whether the SY and SMP chips run the D283 default (burst through the boot log, then pace 1):
/// true unless `--legacy-unpaced` or `NS4_LLE_LEGACY_UNPACED` asks for the burst.
fn p_default_paced() -> bool {
    !nord_sharc::runner::live_sy::legacy_unpaced()
}

/// `NS4_LLE_FX_AMP=C1,C2` (needs `NS4_LLE_FX_INSTALL`): the amp type of the five amp units of FX
/// core 1 and core 2 (`fx_install_at::apply_unit_types`). Unset or malformed: the unit defaults.
pub fn fx_amp_from_env() -> Option<(u32, u32)> {
    let v = std::env::var("NS4_LLE_FX_AMP").ok()?;
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Parses `TICK,ID,DELTA[;TICK,ID,DELTA...]` of `NS4_LLE_PANEL`: encoder turns (`ID` is the
/// firmware's own: Program 6, PIANO SELECT 7) at engine tick `TICK`. A malformed entry is skipped.
pub fn parse_panel(v: &str) -> Vec<(u64, LleEvent)> {
    v.split(';')
        .filter_map(|e| {
            let mut it = e.split(',').map(str::trim);
            let at: u64 = it.next()?.parse().ok()?;
            let index: u8 = it.next()?.parse().ok()?;
            let delta: i16 = it.next()?.parse().ok()?;
            Some((at, LleEvent::Panel(PanelEvent::Encoder { index, delta })))
        })
        .collect()
}

/// `NS4_LLE_PANEL` (opt-in, off by default): panel encoder turns added to the scenario's input,
/// so the firmware's own UI path (Program dial, PIANO SELECT) runs ([`crate::panel_seq`], s25 of
/// `golden-audio.md`). Unset: no event.
pub fn panel_from_env() -> Vec<(u64, LleEvent)> {
    std::env::var("NS4_LLE_PANEL").map_or_else(|_| Vec::new(), |v| parse_panel(&v))
}

/// Applies the `NS4_LLE_FX_AMP` types to an install host, when set.
fn fx_install<H: ArmHost + HasMachine>(fx: FxInstallAt<H>) -> FxInstallAt<H> {
    let fx = fx.with_edits(crate::fx_unit_edit::from_env());
    match fx_amp_from_env() {
        Some((c1, c2)) => fx.with_amp_types(c1, c2),
        None => fx,
    }
}

impl FirmwareWorld {
    /// [`World::build`] with the ASSUMED pitch entry stand-in (`BindAtArm::with_pitch_entry`) on
    /// or off. Off is the run that shows what the firmware writes into `e` by itself
    /// (`docs/research/golden-audio.md` s15).
    pub fn build_with(&self, sc: &Scenario, pitch_entry: bool) -> Result<Built, String> {
        self.build_opts(sc, pitch_entry, false)
    }

    /// [`Self::build_with`] with the stream path: the SY gets no PCM feed and no synthetic staging
    /// fill, and its external-port DMA chain reads the packed stream of the played note from an
    /// external image from the logical word [`CHAIN_STREAM_START`] on (`docs/research/golden-audio.md` s18, s19).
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
            // the ring a voice reads: the decoded stroke of the played note (SY1SY2 only)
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
            for c in chips.chips.iter_mut().filter(|c| c.name == "smp") {
                c.node.set_bus_tap(SMP_BUS_TAP);
                if let Some((at, n)) = smp_pace_from_env() {
                    c.node.set_pace_after(at, n);
                }
            }
        }
        let routes = default_routes(&chips.chips);
        let arm: Box<dyn ArmHost> = match self.sample_for(sc) {
            // the ARM has no sample library: bind one at the chosen tick (`SAMPLE_BIND_TICK`)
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
                // the ARM has no sound library either: serve and select a piano at the chosen tick
                Some(npno) => {
                    let arm: Box<dyn ArmHost> = match fx_install_from_env() {
                        Some((at, every)) => Box::new(fx_install(FxInstallAt::new(arm, at, every))),
                        None => Box::new(arm),
                    };
                    let arm = PianoBindAtArm::new(arm, npno.to_vec(), PIANO_BIND_TICK);
                    Box::new(BootLogArm::new(arm, self.arm_messages()))
                }
                None => match fx_install_from_env() {
                    // opt-in: the firmware's FX stage pump gets its write slots and runs
                    // (`fx_install_at`, `docs/research/lle-fx-stage-install.md`)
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

    /// Like [`World::fingerprint`], with `NS4_LLE_SY_LAYERS` and `boot_ports` passed explicitly
    /// so unit tests do not mutate process-global environment variables.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn fingerprint_with_flags(
        &self,
        sc: &Scenario,
        sy_layers: bool,
        boot_ports: bool,
    ) -> u64 {
        let arm = self.images.arm.as_ref();
        let mut parts: Vec<&[u8]> = vec![];
        if let Some(a) = arm {
            parts.extend([&a.code[..], &a.sram[..]]);
        }
        let (ee_name, ee) = self.eeprom_for(sc).unwrap_or(("", &[]));
        parts.extend([ee_name.as_bytes(), ee]);
        // a pin made with the boot stream is not comparable with one made without it
        parts.push(b"volume127");
        // a run with the library flash is not comparable with one without it
        let flash_tag =
            crate::library_flash::path_from_env().map(|p| p.to_string_lossy().into_owned());
        if let Some(t) = &flash_tag {
            parts.push(t.as_bytes());
        }
        if let Some(b) = self.sample_for(sc) {
            // a pin made with a sample bound is not comparable with one made without it
            parts.extend([&b"sample"[..], b]);
            // the stand-ins around the bind change the run as much as the bytes do
            parts.push(&STAND_IN_TIMES);
        }
        if let Some(b) = self.piano_for(sc) {
            // a pin made with a piano bound is not comparable with one made without it
            parts.extend([&b"piano"[..], b, &PIANO_TICK_BYTES]);
            // the tap changes what the chip outputs as much as the bytes do
            parts.push(b"smp bus tap 9404E int");
        }
        if p_default_paced() {
            // the live path paces after the boot log (D283): another run than the burst one
            parts.push(b"sy smp pace default d283");
        }
        let pace_bytes = self
            .piano_for(sc)
            .and(smp_pace_from_env())
            .map(|(a, n)| [a.to_le_bytes(), (n as u64).to_le_bytes()].concat());
        if let Some(b) = &pace_bytes {
            // a paced SMP is another run than the burst one
            parts.push(b"smp pace after");
            parts.push(b);
        }
        let panel_env = std::env::var("NS4_LLE_PANEL").ok();
        if let Some(p) = &panel_env {
            // a run with panel turns is another run than one without
            parts.push(b"panel");
            parts.push(p.as_bytes());
        }
        let fx_bytes =
            fx_install_from_env().map(|(a, e)| [a.to_le_bytes(), e.to_le_bytes()].concat());
        if let Some(b) = &fx_bytes {
            // a pin made with the FX stage install is not comparable with one made without it
            parts.push(b"fx install");
            parts.push(b);
        }
        let amp_bytes = fx_amp_from_env().map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat());
        if let Some(b) = &amp_bytes {
            parts.push(b"fx amp");
            parts.push(b);
        }
        let edit_env = std::env::var("NS4_LLE_FX_EDIT").ok();
        if let Some(e) = &edit_env {
            // a run with effect edits is another run than one without
            parts.push(b"fx edit");
            parts.push(e.as_bytes());
        }
        if sy_layers {
            // a pin made with SY layer B/C routing is not comparable with one made without it
            parts.push(b"sy layers");
        }
        if boot_ports {
            // a pin made with live boot-recall port capture differs from a boot-log replay pin
            parts.push(b"boot_ports");
        }
        parts.push(b"boot_log");
        parts.push(self.boot_log.as_deref().unwrap_or(&[]));
        for (i, b) in self.chips(sc) {
            parts.extend([SLOTS[i].5.as_bytes(), &b[..]]);
        }
        fingerprint(parts)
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
        )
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
                    let model = if p.smp {
                        SyModel::smp(SY_ISRS)
                    } else {
                        SyModel::new(SY_ISRS)
                    }
                    // D275 and D283: the boot log commands arrive in groups that need one interrupt
                    // (burst), the notes after it at pace 1: the replay follows the engine node
                    .live();
                    let mut model = model;
                    if p.smp && self.piano_for(sc).is_some() {
                        model.bus_tap = Some(SMP_BUS_TAP);
                        if let Some((at, n)) = smp_pace_from_env() {
                            model = model.with_pace_after(at, n);
                        }
                    }
                    if !p.smp {
                        if let Some(sample) = self.sample_for(sc) {
                            // the ring a voice reads: the decoded stroke of the played note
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

    /// A directory with placeholder files: `open` reads bytes and parses nothing.
    fn fake_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nord_lle_fw_{tag}_{}", std::process::id()));
        for (sub, file) in [
            ("arm", "bank0_CODE.bin"),
            ("arm", "bank0_SRAM.bin"),
            ("PNO", "core1_sram.bin"),
        ] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join(file), [1u8, 2, 3]).unwrap();
        }
        dir
    }

    #[test]
    fn a_boot_log_in_the_directory_is_read_and_changes_the_fingerprint() {
        use crate::golden::scenario::find;
        let dir = fake_dir("bootlog");
        let sc = find("idle").unwrap();
        let without = FirmwareWorld::open(&dir).unwrap();
        assert!(without.boot_messages().is_empty());
        std::fs::write(
            dir.join(BOOT_LOG_FILE),
            "{\"phase\": \"boot\", \"comm\": 3, \"path\": 1, \"w1\": \"0x92406\", \"w2\": \"0x2a\"}
             {\"phase\": \"settle 1\", \"comm\": 3, \"path\": 1, \"w1\": \"0x1\", \"w2\": \"0x2\"}
",
        )
        .unwrap();
        let with = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let m = with.boot_messages();
        assert_eq!(m.len(), 1, "only the boot phase is replayed");
        assert_eq!((m[0].comm, m[0].word1, m[0].word2), (3, 0x92406, 0x2a));
        assert_ne!(
            without.fingerprint(sc),
            with.fingerprint(sc),
            "a pin made with the boot stream must not match one made without it"
        );
    }

    #[test]
    fn the_arm_messages_end_with_the_volume_event_even_without_a_boot_log() {
        let dir = fake_dir("volume");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(w.boot_messages().is_empty());
        let m = w.arm_messages();
        assert_eq!(m.len(), 1, "no boot log: only the volume event");
        let want = master_volume_message(MASTER_VOLUME);
        assert_eq!(
            (m[0].comm, m[0].word1, m[0].word2),
            (want.comm, want.word1, want.word2)
        );
    }

    #[test]
    fn a_scenario_eeprom_replaces_the_default_for_that_scenario_only() {
        use crate::golden::scenario::{find, SAMPLE_EEPROM};
        let dir = fake_dir("eeprom");
        std::fs::write(dir.join("arm").join("eeprom.bin"), [9u8; 4]).unwrap();
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_EEPROM), [7u8; 4]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (sy, idle) = (find("sy-key").unwrap(), find("idle").unwrap());
        assert_eq!(
            before.eeprom_for(sy),
            Some(("arm/eeprom.bin", &[9u8; 4][..]))
        );
        assert_eq!(after.eeprom_for(sy), Some((SAMPLE_EEPROM, &[7u8; 4][..])));
        assert_eq!(
            after.eeprom_for(idle),
            before.eeprom_for(idle),
            "idle keeps the default"
        );
        assert_ne!(before.fingerprint(sy), after.fingerprint(sy));
        assert_eq!(before.fingerprint(idle), after.fingerprint(idle));
    }

    #[test]
    fn a_scenario_sample_enters_the_fingerprint_of_that_scenario_only() {
        use crate::golden::scenario::{find, SAMPLE_FILE};
        let dir = fake_dir("sample");
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_FILE), [5u8; 8]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_FILE), [6u8; 8]).unwrap();
        let other = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (sy, smp) = (find("sy-key").unwrap(), find("smp-key").unwrap());
        assert_eq!(before.sample_for(sy), None);
        assert_eq!(after.sample_for(sy), Some(&[5u8; 8][..]));
        assert_eq!(after.sample_for(smp), None, "only sy-key binds a sample");
        assert_ne!(before.fingerprint(sy), after.fingerprint(sy));
        assert_ne!(
            after.fingerprint(sy),
            other.fingerprint(sy),
            "the bytes count"
        );
        assert_eq!(before.fingerprint(smp), after.fingerprint(smp));
    }

    #[test]
    fn a_scenario_piano_enters_the_fingerprint_of_that_scenario_only() {
        use crate::golden::scenario::{find, PIANO_FILE};
        let dir = fake_dir("piano");
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(PIANO_FILE), [5u8; 8]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(PIANO_FILE), [6u8; 8]).unwrap();
        let other = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (smp, sy) = (find("smp-key").unwrap(), find("sy-key").unwrap());
        assert_eq!(before.piano_for(smp), None);
        assert_eq!(after.piano_for(smp), Some(&[5u8; 8][..]));
        assert_eq!(after.piano_for(sy), None, "only smp-key binds a piano");
        assert_ne!(before.fingerprint(smp), after.fingerprint(smp));
        assert_ne!(
            after.fingerprint(smp),
            other.fingerprint(smp),
            "the bytes count"
        );
        assert_eq!(before.fingerprint(sy), after.fingerprint(sy));
    }

    #[test]
    fn the_environment_names_the_directory() {
        assert_eq!(DIR_ENV, "NS4_LLE_DIR");
        assert_eq!(
            dir_from_env().is_some(),
            std::env::var_os(DIR_ENV).is_some()
        );
    }

    #[test]
    fn sy_layers_and_boot_ports_change_the_firmware_fingerprint() {
        use crate::golden::scenario::find;
        let dir = fake_dir("sylayers");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let sc = find("sy-key").unwrap();
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false),
            w.fingerprint_with_flags(sc, true, false),
            "a pin made with SY layer B/C routing must not match one made without it"
        );
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false),
            w.fingerprint_with_flags(sc, false, true),
            "a pin made with boot_ports must not match one made without it"
        );
        assert_eq!(
            w.fingerprint(sc),
            w.fingerprint_with_flags(
                sc,
                nord_sharc::runner::lle_system::sy_layers_enabled(),
                false
            ),
            "FirmwareWorld::fingerprint must stay independent of NS4_LLE_BOOT_PORTS"
        );
    }
}
