//! Scheduled DSP writes for controlled offline probes in `lle_engine_run`.
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;
use nord_lle::arm::{ArmHost, ArmTierStats};
use nord_lle::tiers::ArmTier;

/// Injects explicitly requested messages after the given number of ARM ticks.
///
/// This is a diagnostic intervention, not a model of firmware behavior. It keeps writes on the
/// normal ARM-to-DSP routing path so their effect can be compared with firmware-generated writes.
pub struct ScheduledMessagesArm {
    inner: Box<dyn ArmHost>,
    completed_ticks: u64,
    messages: Vec<(u64, Message)>,
    next: usize,
}

impl ScheduledMessagesArm {
    pub fn new(inner: Box<dyn ArmHost>, mut messages: Vec<(u64, Message)>) -> Self {
        messages.sort_by_key(|(tick, _)| *tick);
        Self {
            inner,
            completed_ticks: 0,
            messages,
            next: 0,
        }
    }
}

impl ArmHost for ScheduledMessagesArm {
    fn bind_piano(
        &mut self,
        npno: &[u8],
        entry: u32,
        layer: nord_lle::sound_bind::PianoLayer,
        select_arg: u32,
        dsp_ready: bool,
    ) -> Result<String, String> {
        self.inner
            .bind_piano(npno, entry, layer, select_arg, dsp_ready)
    }
    fn tick(&mut self) -> Result<(), String> {
        self.inner.tick()?;
        self.completed_ticks = self.completed_ticks.saturating_add(1);
        Ok(())
    }

    fn take_messages(&mut self, out: &mut Vec<Message>) {
        self.inner.take_messages(out);
        while self.next < self.messages.len() && self.messages[self.next].0 <= self.completed_ticks
        {
            out.push(self.messages[self.next].1);
            self.next += 1;
        }
    }

    fn midi(&mut self, bytes: &[u8]) {
        self.inner.midi(bytes);
    }
    fn panel(&mut self, event: PanelEvent) -> bool {
        self.inner.panel(event)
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
    use nord_lle::arm::FakeArm;

    fn msg(value: u32) -> (u64, Message) {
        (
            2,
            Message {
                path: 1,
                comm: 4,
                word1: 0x9403e,
                word2: value,
                pc: 0,
                age: 0,
            },
        )
    }

    #[test]
    fn scheduled_messages_are_emitted_after_their_arm_tick_in_sorted_order() {
        let mut arm = ScheduledMessagesArm::new(
            Box::new(FakeArm::default()),
            vec![
                msg(2),
                (
                    1,
                    Message {
                        word2: 1,
                        ..msg(1).1
                    },
                ),
            ],
        );
        let mut out = Vec::new();
        arm.tick().unwrap();
        arm.take_messages(&mut out);
        assert_eq!(out.iter().map(|m| m.word2).collect::<Vec<_>>(), [1]);
        out.clear();
        arm.tick().unwrap();
        arm.take_messages(&mut out);
        assert_eq!(out.iter().map(|m| m.word2).collect::<Vec<_>>(), [2]);
    }
}
