//! [`PianoBindAtArm`]: an [`ArmHost`] that serves and selects one piano `.npno` at a chosen tick,
//! the piano twin of `sample_bind_at::BindAtArm` (the golden `smp-key` scenario).
//!
//! The Rust boot has no storage model, so the firmware's sound pool stays empty and the piano
//! layer has no object (OQ49, `docs/research/piano-sound-load.md`). The bind stands in for
//! whatever makes the firmware load and select on a program recall. The file is read by the
//! caller at run time (D20).

use crate::arm::{ArmHost, ArmTierStats};
use crate::sound_bind::PianoLayer;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;

/// Library entry the `.npno` is served as (the Python harness serves entry 1 on volume 0, so the
/// loader stores id 1 and select finds it). EMPIRICAL: `piano-sound-load.md` s2.
pub const ENTRY: u32 = 1;

/// Runs `inner`, calling `inner.bind_piano` once before tick number `at` (0 = before the first).
pub struct PianoBindAtArm {
    inner: Box<dyn ArmHost>,
    npno: Vec<u8>,
    at: u64,
    ticks: u64,
    done: bool,
    /// What the bind reported (`BindReport` text), or its error that fails the next tick.
    report: Option<Result<String, String>>,
}

impl PianoBindAtArm {
    pub fn new(inner: Box<dyn ArmHost>, npno: Vec<u8>, at: u64) -> Self {
        Self {
            inner,
            npno,
            at,
            ticks: 0,
            done: false,
            report: None,
        }
    }

    /// What the bind reported, once it ran.
    pub fn report(&self) -> Option<&Result<String, String>> {
        self.report.as_ref()
    }
}

impl ArmHost for PianoBindAtArm {
    fn tick(&mut self) -> Result<(), String> {
        if !self.done && self.ticks >= self.at {
            self.done = true;
            let r = self
                .inner
                .bind_piano(&self.npno, ENTRY, PianoLayer::A, 0, true);
            self.report = Some(r);
        }
        if let Some(Err(e)) = &self.report {
            return Err(format!("piano bind at tick {}: {e}", self.at));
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
    fn peek32(&mut self, addr: u32) -> Option<u32> {
        self.inner.peek32(addr)
    }
    fn feed_return(&mut self, chip: u32, core: u32, dm: u32, word: u32) -> bool {
        self.inner.feed_return(chip, core, dm, word)
    }
    fn call_count(&mut self, addr: u32, install: bool) -> Option<(u64, [u32; 4])> {
        self.inner.call_count(addr, install)
    }
    fn machine_dbg(&mut self) -> Option<&mut nord_arm::machine::Machine> {
        self.inner.machine_dbg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(u64, usize, u32, PianoLayer)>>>;

    /// Records the bind: `(tick it ran at, npno length, entry, layer)`.
    struct Spy {
        ticks: u64,
        seen: Seen,
        fail: bool,
    }
    impl ArmHost for Spy {
        fn tick(&mut self) -> Result<(), String> {
            self.ticks += 1;
            Ok(())
        }
        fn take_messages(&mut self, _: &mut Vec<Message>) {}
        fn midi(&mut self, _: &[u8]) {}
        fn bind_piano(
            &mut self,
            npno: &[u8],
            entry: u32,
            layer: PianoLayer,
            _: u32,
            _: bool,
        ) -> Result<String, String> {
            self.seen
                .lock()
                .unwrap()
                .push((self.ticks, npno.len(), entry, layer));
            if self.fail {
                Err("no manager".into())
            } else {
                Ok("bound".into())
            }
        }
        fn state_hash(&self) -> u64 {
            0
        }
        fn insns(&self) -> u64 {
            0
        }
    }

    fn spy(fail: bool) -> (Box<Spy>, Seen) {
        let seen = Arc::new(Mutex::new(vec![]));
        (
            Box::new(Spy {
                ticks: 0,
                seen: seen.clone(),
                fail,
            }),
            seen,
        )
    }

    #[test]
    fn the_piano_is_bound_once_before_the_chosen_tick_on_layer_a() {
        let (s, seen) = spy(false);
        let mut a = PianoBindAtArm::new(s, vec![1, 2, 3], 3);
        for _ in 0..6 {
            a.tick().unwrap();
        }
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(3, 3, ENTRY, PianoLayer::A)],
            "one bind, after 3 inner ticks"
        );
        assert_eq!(a.report(), Some(&Ok("bound".to_string())));
    }

    #[test]
    fn a_failed_bind_fails_the_run_with_the_tick() {
        let (s, _) = spy(true);
        let mut a = PianoBindAtArm::new(s, vec![0], 0);
        let e = a.tick().unwrap_err();
        assert!(
            e.contains("piano bind at tick 0") && e.contains("no manager"),
            "{e}"
        );
    }
}
