//! The ARM0 side of the engine behind a trait, so the engine runs against the real firmware
//! machine ([`Arm0`]) or a scripted fake (unit tests, no firmware).

use crate::arm_tier;
use crate::tick_budget::TickBudget;
use crate::tiers::ArmTier;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::sb::SbState;
use nord_arm::machine::system::Message;
use nord_arm::machine::{Machine, Stop};
use nord_core::lle_io::PanelEvent;

/// The budget [`Arm0`] starts with: [`TickBudget::Legacy`] until D268 is accepted. Switching the
/// default to [`TickBudget::Hardware`] changes the message timing of every golden digest in the
/// repository (`docs/research/arm-tick-budget.md` s5), so it is one line here and one decision.
pub const DEFAULT_TICK_BUDGET: TickBudget = TickBudget::Legacy;
/// ARM instructions per 24 kHz timer tick of [`DEFAULT_TICK_BUDGET`].
///
/// ASSUMED while the default is [`TickBudget::Legacy`] (the "1 ms" harness figure of
/// `tools/arm_steady.py`, 10.5 times the hardware ceiling); see [`crate::tick_budget`] for the
/// firmware-derived value and the evidence.
pub const TICK_INSNS: u64 = DEFAULT_TICK_BUDGET.insns();
/// ASSUMED: instruction budget of the boot to the main loop (`arm-lle-bench` uses 1.5 G; the OS
/// v1.66 boot needs about 232 M).
pub const BOOT_BUDGET: u64 = 1_500_000_000;

/// Counters of the ARM tier (a measurement, never part of the digest), since the last
/// [`ArmHost::set_tier`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArmTierStats {
    pub tier: ArmTier,
    /// Native code is installed (`Native` requested, feature `sb-native`, host runs it); false on
    /// `Native` means the tier runs on tier 2.
    pub native_active: bool,
    pub built: u64,
    pub enters: u64,
    pub guest_in_traces: u64,
    pub guest_in_tier1: u64,
    pub guest_generic: u64,
    pub flushes: u64,
    pub dropped: u64,
    pub shadow_mismatches: u64,
    pub idle: IdleStats,
}

/// What the engine needs from ARM0.
pub trait ArmHost {
    /// Runs one timer tick of virtual time.
    fn tick(&mut self) -> Result<(), String>;
    /// Appends the DSP messages completed since the last call to `out`.
    fn take_messages(&mut self, out: &mut Vec<Message>);
    /// Queues raw MIDI bytes on the ARM UART.
    fn midi(&mut self, bytes: &[u8]);
    /// Applies a panel edit; `false` when it is not modelled.
    fn panel(&mut self, _e: PanelEvent) -> bool {
        false
    }
    /// Hash of the architectural state (determinism checks); 0 for a double.
    fn state_hash(&self) -> u64 {
        0
    }
    /// Instructions retired so far (0 for a double).
    fn insns(&self) -> u64 {
        0
    }
    /// Switches the execution tier between ticks. The architectural state is untouched: every tier
    /// continues from exactly the state the previous one left. A host without tiers accepts only
    /// [`ArmTier::Baseline`].
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        match tier {
            ArmTier::Baseline => Ok(()),
            t => Err(format!("this ARM host has no tier {}", t.name())),
        }
    }
    /// The tier in use.
    fn tier(&self) -> ArmTier {
        ArmTier::Baseline
    }
    /// Counters of the tier, `None` for a host without any.
    fn tier_stats(&self) -> Option<ArmTierStats> {
        None
    }
}

impl<T: ArmHost + ?Sized> ArmHost for Box<T> {
    fn tick(&mut self) -> Result<(), String> {
        (**self).tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        (**self).take_messages(out);
    }
    fn midi(&mut self, bytes: &[u8]) {
        (**self).midi(bytes);
    }
    fn panel(&mut self, e: PanelEvent) -> bool {
        (**self).panel(e)
    }
    fn state_hash(&self) -> u64 {
        (**self).state_hash()
    }
    fn insns(&self) -> u64 {
        (**self).insns()
    }
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        (**self).set_tier(tier)
    }
    fn tier(&self) -> ArmTier {
        (**self).tier()
    }
    fn tier_stats(&self) -> Option<ArmTierStats> {
        (**self).tier_stats()
    }
}

/// The real ARM0: [`Machine`] with idle skipping and the native DSP return source.
pub struct Arm0 {
    pub machine: Machine,
    pub idle: IdleStats,
    pub tick_insns: u64,
    /// Instructions the boot executed (virtual).
    pub boot_insns: u64,
    /// The superblock state, used while `tier` is not `Baseline` (`arm_tier`).
    pub sb: SbState,
    tier: ArmTier,
    native_active: bool,
    /// Counters of the tier periods that ended (a new `SbState` starts at zero).
    banked: ArmTierStats,
}

impl Arm0 {
    /// Boots `code` (`bank0_CODE.bin`) and `sram` (`bank0_SRAM.bin`) to the main loop; `eeprom`
    /// is the 256 KB I2C image (program store), blank when `None`. Installs the DSP return
    /// layers and the real timer (the `arm-lle-bench` sequence).
    pub fn boot(code: &[u8], sram: &[u8], eeprom: Option<&[u8]>) -> Result<Self, String> {
        let mut m = Machine::new();
        m.prepare_system(code, sram)
            .map_err(|s| format!("ARM0 init array stopped: {}", m.stop_reason(s)))?;
        if let (Some(e), Some(i2c)) = (eeprom, m.bus.i2c.as_mut()) {
            i2c.load_image(e);
        }
        let mut idle = IdleStats::default();
        let (n, _, stop) = m.boot_system(BOOT_BUDGET, &mut idle);
        if stop != Stop::Until && stop != Stop::StopPc {
            return Err(format!(
                "ARM0 boot ended with {stop:?} at pc {:#x} after {n} instructions",
                m.cpu.pc()
            ));
        }
        Ok(Self::from_booted(m, n))
    }

    /// Sets the instructions ARM0 runs per engine tick.
    pub fn set_tick_budget(&mut self, b: TickBudget) {
        self.tick_insns = b.insns();
    }

    /// Wraps a machine that already booted (also used by tests on tiny programs).
    pub fn from_booted(mut m: Machine, boot_insns: u64) -> Self {
        m.install_dsp_ports();
        m.install_dsp_return();
        m.enable_real_timer();
        Self {
            machine: m,
            idle: IdleStats::default(),
            tick_insns: TICK_INSNS,
            boot_insns,
            sb: SbState::default(),
            tier: ArmTier::Baseline,
            native_active: false,
            banked: ArmTierStats::default(),
        }
    }
}

impl ArmHost for Arm0 {
    fn tick(&mut self) -> Result<(), String> {
        let stop = match self.tier {
            ArmTier::Baseline => self.machine.run_tick_idle(self.tick_insns, &mut self.idle),
            ArmTier::Superblock | ArmTier::Native => arm_tier::tick(
                &mut self.machine,
                &mut self.sb,
                self.tick_insns,
                &mut self.idle,
            ),
        };
        match stop {
            Stop::Budget => Ok(()),
            s => Err(format!(
                "ARM0 stopped: {s:?} at pc {:#x}",
                self.machine.cpu.pc()
            )),
        }
    }

    fn take_messages(&mut self, out: &mut Vec<Message>) {
        self.machine.drain_messages_into(out);
    }

    fn midi(&mut self, bytes: &[u8]) {
        self.machine.send_midi(bytes);
    }

    fn state_hash(&self) -> u64 {
        self.machine.state_hash()
    }

    fn insns(&self) -> u64 {
        self.machine.cpu.insns
    }

    /// A new tier starts from an empty trace cache: the baseline ticks pop `Mem::stale_code`
    /// without telling the state, so traces kept from before would be stale. The counters of the
    /// period that ends are kept ([`ArmHost::tier_stats`] sums all periods).
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        if tier == ArmTier::Native && !cfg!(feature = "sb-native") {
            return Err(
                "ARM tier `sb-native` needs a build with feature nord-lle/sb-native".into(),
            );
        }
        self.banked = self.counters();
        let (sb, native) = arm_tier::new_state(tier);
        self.sb = sb;
        self.native_active = native;
        self.tier = tier;
        Ok(())
    }

    fn tier(&self) -> ArmTier {
        self.tier
    }

    fn tier_stats(&self) -> Option<ArmTierStats> {
        Some(self.counters())
    }
}

impl Arm0 {
    /// The banked counters plus those of the live `SbState`.
    fn counters(&self) -> ArmTierStats {
        let (s, b) = (&self.sb.stats, &self.banked);
        ArmTierStats {
            tier: self.tier,
            native_active: self.native_active,
            built: b.built + s.built,
            enters: b.enters + s.enters,
            guest_in_traces: b.guest_in_traces + s.guest_in_traces,
            guest_in_tier1: b.guest_in_tier1 + s.guest_in_tier1,
            guest_generic: b.guest_generic + s.guest_generic,
            flushes: b.flushes + s.flushes,
            dropped: b.dropped + s.dropped,
            shadow_mismatches: b.shadow_mismatches + s.shadow_mismatches,
            idle: self.idle,
        }
    }
}

/// Scripted ARM for tests: emits the listed messages on the listed ticks.
#[derive(Default)]
pub struct FakeArm {
    /// `(tick index, message)`, tick 0 is the first call of [`ArmHost::tick`].
    pub script: Vec<(u64, Message)>,
    pub ticks: u64,
    pub midi_seen: Vec<Vec<u8>>,
    pub pending: Vec<Message>,
    /// Tick at which `tick` fails (fault injection).
    pub fail_at: Option<u64>,
    /// The tier last set. The double has no tiers: it accepts every one and behaves the same, so
    /// one test matrix runs with and without a real machine.
    pub tier: ArmTier,
}

impl ArmHost for FakeArm {
    fn tick(&mut self) -> Result<(), String> {
        if self.fail_at == Some(self.ticks) {
            return Err(format!("fake ARM fault at tick {}", self.ticks));
        }
        let t = self.ticks;
        self.pending
            .extend(self.script.iter().filter(|(k, _)| *k == t).map(|(_, m)| *m));
        self.ticks += 1;
        Ok(())
    }

    fn take_messages(&mut self, out: &mut Vec<Message>) {
        out.append(&mut self.pending);
    }

    fn midi(&mut self, bytes: &[u8]) {
        self.midi_seen.push(bytes.to_vec());
    }

    fn insns(&self) -> u64 {
        self.ticks
    }

    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.tier = tier;
        Ok(())
    }

    fn tier(&self) -> ArmTier {
        self.tier
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boxed_host_forwards_every_call() {
        let mut b: Box<dyn ArmHost> = Box::new(FakeArm::default());
        b.tick().unwrap();
        b.midi(&[1]);
        assert!(!b.panel(PanelEvent::Key {
            id: 1,
            pressed: true
        }));
        assert_eq!((b.insns(), b.state_hash()), (1, 0));
        let mut out = Vec::new();
        b.take_messages(&mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn fake_arm_emits_scripted_messages_on_their_tick() {
        let m = Message {
            path: 1,
            comm: 3,
            word1: 5,
            word2: 6,
            pc: 0,
        };
        let mut a = FakeArm {
            script: vec![(1, m)],
            ..Default::default()
        };
        let mut out = Vec::new();
        a.tick().unwrap();
        a.take_messages(&mut out);
        assert!(out.is_empty());
        a.tick().unwrap();
        a.take_messages(&mut out);
        assert_eq!(out, vec![m]);
        a.fail_at = Some(2);
        assert!(a.tick().is_err());
    }

    #[test]
    fn the_default_budget_is_the_legacy_one_and_can_be_switched_to_the_hardware_figure() {
        assert_eq!(TICK_INSNS, 200_000);
        let mut a = Arm0::from_booted(Machine::new(), 0);
        assert_eq!(a.tick_insns, TICK_INSNS);
        a.set_tick_budget(TickBudget::Hardware);
        assert_eq!(a.tick_insns, 19_000);
        a.set_tick_budget(TickBudget::Insns(12_500));
        assert_eq!(a.tick_insns, 12_500);
    }

    #[test]
    fn arm0_ticks_a_tiny_program_and_reports_a_stop() {
        // `b .` at 0xC0000000: a pure spin, the whole tick budget is skipped
        let mut m = Machine::new();
        m.bus.mem.write32(0xC000_0000, 0xEAFF_FFFE);
        m.cpu.r[15] = 0xC000_0000;
        let mut a = Arm0::from_booted(m, 0);
        a.tick_insns = 10_000;
        a.tick().unwrap();
        a.tick().unwrap();
        assert!(a.insns() >= 20_000);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert!(out.is_empty());
        // an undefined instruction ends the run with a named fault
        let mut m = Machine::new();
        m.bus.mem.write32(0xC000_0000, 0xE7F0_00F0);
        m.cpu.r[15] = 0xC000_0000;
        let mut a = Arm0::from_booted(m, 0);
        assert!(a.tick().unwrap_err().contains("ARM0 stopped"));
    }
}
