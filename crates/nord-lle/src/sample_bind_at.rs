//! [`BindAtArm`]: an [`Arm0`] that binds its library sample at a chosen tick instead of right
//! after the boot (`tools/arm_dsp_live.py` binds after its 400 tick idle phase, so the recall has
//! settled and the ARM has already sent its program-load messages).

use crate::arm::{Arm0, ArmHost, ArmTierStats};
use crate::sample_bind::bind_samples;
use crate::sound_bind::PianoLayer;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;

/// Runs `inner`, calling [`bind_samples`] once before tick number `at` (0 = before the first).
pub struct BindAtArm {
    pub inner: Arm0,
    sample: Vec<u8>,
    at: u64,
    ticks: u64,
    done: bool,
    /// The bind's error, kept so the engine run fails with it.
    error: Option<String>,
}

impl BindAtArm {
    pub fn new(inner: Arm0, sample: Vec<u8>, at: u64) -> Self {
        Self {
            inner,
            sample,
            at,
            ticks: 0,
            done: false,
            error: None,
        }
    }

    /// `true` once the bind ran (successfully or not).
    pub fn bound(&self) -> bool {
        self.done
    }
}

impl ArmHost for BindAtArm {
    fn tick(&mut self) -> Result<(), String> {
        if !self.done && self.ticks >= self.at {
            self.done = true;
            if let Err(e) = bind_samples(&mut self.inner.machine, &self.sample) {
                self.error = Some(format!("sample bind at tick {}: {e}", self.ticks));
            }
        }
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.ticks += 1;
        self.inner.tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        self.inner.take_messages(out);
    }
    fn midi(&mut self, bytes: &[u8]) {
        self.inner.midi(bytes);
    }
    fn bind_piano(
        &mut self,
        npno: &[u8],
        entry: u32,
        layer: PianoLayer,
        select_arg: u32,
        dsp_ready: bool,
    ) -> Result<String, String> {
        self.inner
            .bind_piano(npno, entry, layer, select_arg, dsp_ready)
    }
    fn panel(&mut self, e: PanelEvent) -> bool {
        self.inner.panel(e)
    }
    fn state_hash(&self) -> u64 {
        self.inner.state_hash()
    }
    fn insns(&self) -> u64 {
        self.inner.insns()
    }
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.inner.set_tier(tier)
    }
    fn tier(&self) -> ArmTier {
        self.inner.tier()
    }
    fn tier_stats(&self) -> Option<ArmTierStats> {
        self.inner.tier_stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_arm::machine::Machine;

    /// A booted machine with a loop `b .` at the reset vector; no sample manager, no flagged
    /// layer, so the bind is a no-op that still counts as done.
    fn arm() -> Arm0 {
        let mut m = Machine::new();
        m.write32(0, 0xEAFF_FFFE);
        m.cpu.set_pc(0);
        Arm0::from_booted(m, 0)
    }

    #[test]
    fn the_bind_runs_once_before_the_chosen_tick() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 2);
        a.tick().unwrap();
        a.tick().unwrap();
        assert!(!a.bound(), "two ticks done, the bind waits for tick 2");
        a.tick().unwrap();
        assert!(a.bound());
        a.tick().unwrap();
    }

    #[test]
    fn tick_zero_binds_before_the_first_tick() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 0);
        assert!(!a.bound());
        a.tick().unwrap();
        assert!(a.bound());
    }
}
