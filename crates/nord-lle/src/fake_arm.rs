//! Scripted ARM host for tests: emits listed messages on listed ticks (no firmware).

use crate::arm::ArmHost;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;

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
    fn fake_arm_emits_scripted_messages_on_their_tick() {
        let m = Message {
            path: 1,
            comm: 3,
            word1: 5,
            word2: 6,
            pc: 0,
            age: 0,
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
}
