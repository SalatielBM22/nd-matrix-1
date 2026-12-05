//! [`BindAtArm`]: an [`Arm0`] that binds its library sample at a chosen tick instead of right
//! after the boot (`tools/arm_dsp_live.py` binds after its 400 tick idle phase, so the recall has
//! settled and the ARM has already sent its program-load messages).

use crate::arm::{Arm0, ArmHost, ArmTierStats};
use crate::sample_bind::bind_samples;
use crate::sound_bind::PianoLayer;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;
use nord_core::sinc::step_join::table_entry_for_key;

/// Runs `inner`, calling [`bind_samples`] once before tick number `at` (0 = before the first).
pub struct BindAtArm {
    pub inner: Arm0,
    sample: Vec<u8>,
    at: u64,
    ticks: u64,
    done: bool,
    /// The bind's error, kept so the engine run fails with it.
    error: Option<String>,
    /// Ticks the messages that follow a voice PREPARE wait before the SY sees them (0 = none).
    hold: u64,
    held: Vec<Message>,
    release_at: Option<u64>,
    /// Key of the last note on (for the pitch entry), and whether to write the entry at GO.
    key: Option<u8>,
    pitch_entry: bool,
}

/// SY comm number and the voice PREPARE state word (`DspReturn`, `docs/research/sy-live-chip.md`).
const SY_COMM: u8 = 3;
const PREPARE: u32 = 0x1C_07CD;
/// GO state word, voice 0 state address `0x92414` and the pitch entry word of slot 0 (lane x,
/// `DM(0x9354A)`, low half): `sy-pitch-entry-writer.md` s2.
const GO: u32 = 0x1C_084C;
const STATE_WORD0: u32 = 0x92414;
const PITCH_ENTRY0: u32 = 0x9354A;
/// Tick word counts per read inside an interrupt (`Machine::irq_tick_step`). ASSUMED: the real
/// timer counts inside the handler; 1, 4, 64 and 1000 give the same run (`golden-audio.md` s10).
pub const IRQ_TICK_STEP: u64 = 1;

impl BindAtArm {
    pub fn new(inner: Arm0, sample: Vec<u8>, at: u64) -> Self {
        Self {
            inner,
            sample,
            at,
            ticks: 0,
            done: false,
            error: None,
            hold: 0,
            held: Vec::new(),
            release_at: None,
            key: None,
            pitch_entry: false,
        }
    }

    /// Writes the SY pitch entry `e` of slot 0 just before the GO of voice 0, from the last note on
    /// (`table_entry_for_key`). ASSUMED stand-in: no ARM message, DSP store or DMA writes `e` in any
    /// run (`docs/research/sy-pitch-entry-writer.md`), so this is the entry the model needs, not one
    /// read from firmware.
    pub fn with_pitch_entry(mut self) -> Self {
        self.pitch_entry = true;
        self
    }

    /// Delays every message sent after a voice PREPARE by `ticks` ticks. ASSUMED stand-in: the
    /// real SY runs about ten passes between PREPARE and GO (Python: pass 814 to 824), but the
    /// Rust ARM does that wait inside one interrupt, so the SY sees both in one pass. The wait
    /// itself now ends on the timer (`IRQ_TICK_STEP`); what is missing is the DSPs running meanwhile.
    pub fn with_prepare_hold(mut self, ticks: u64) -> Self {
        self.hold = ticks;
        self
    }

    /// The messages the SY may see now: held ones wait for the PREPARE gap.
    fn ready(&mut self, out: &mut Vec<Message>) {
        if self.hold == 0 {
            self.inner.take_messages(out);
            return;
        }
        if self.release_at.is_some_and(|at| self.ticks >= at) {
            out.append(&mut self.held);
            self.release_at = None;
        }
        let mut fresh = Vec::new();
        self.inner.take_messages(&mut fresh);
        for m in fresh {
            if self.release_at.is_some() {
                self.held.push(m);
                continue;
            }
            out.push(m);
            if m.comm == SY_COMM && m.word2 == PREPARE {
                self.release_at = Some(self.ticks + self.hold);
            }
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
            self.inner.machine.irq_tick_step = IRQ_TICK_STEP;
        }
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.ticks += 1;
        self.inner.tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        let mut ready = Vec::new();
        self.ready(&mut ready);
        for m in ready {
            if let (true, Some(key)) = (self.pitch_entry, self.key) {
                if m.comm == SY_COMM && m.word1 == STATE_WORD0 && m.word2 == GO {
                    out.push(Message {
                        word1: PITCH_ENTRY0,
                        word2: u32::from(table_entry_for_key(i32::from(key))),
                        ..m
                    });
                }
            }
            out.push(m);
        }
    }
    fn midi(&mut self, bytes: &[u8]) {
        if let [0x90, key, vel] = bytes {
            if *vel > 0 {
                self.key = Some(*key);
            }
        }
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

    fn msg(word2: u32) -> Message {
        Message {
            path: 1,
            comm: SY_COMM,
            word1: 0x92414,
            word2,
            pc: 0,
        }
    }

    #[test]
    fn messages_after_a_prepare_wait_for_the_hold() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 1000).with_prepare_hold(3);
        a.inner
            .machine
            .bus
            .messages
            .extend([msg(1), msg(PREPARE), msg(2), msg(3)]);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        let words: Vec<u32> = out.iter().map(|m| m.word2).collect();
        assert_eq!(
            words,
            [1, PREPARE],
            "the PREPARE goes out, what follows waits"
        );
        for _ in 0..2 {
            a.tick().unwrap();
        }
        out.clear();
        a.take_messages(&mut out);
        assert!(out.is_empty(), "two ticks later it still waits");
        a.tick().unwrap();
        a.take_messages(&mut out);
        let words: Vec<u32> = out.iter().map(|m| m.word2).collect();
        assert_eq!(words, [2, 3], "released in order after three ticks");
    }

    #[test]
    fn the_pitch_entry_is_written_just_before_the_go_of_voice_zero() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 1000).with_pitch_entry();
        a.inner.machine.bus.messages.extend([msg(GO)]);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert_eq!(out.len(), 1, "no note on yet: no entry to write");
        a.midi(&[0x90, 60, 100]);
        out.clear();
        a.inner.machine.bus.messages.extend([msg(1), msg(GO)]);
        a.take_messages(&mut out);
        let got: Vec<(u32, u32)> = out.iter().map(|m| (m.word1, m.word2)).collect();
        assert_eq!(
            got,
            [(0x92414, 1), (0x9354A, 0x316), (0x92414, GO)],
            "key 60 is the entry 0x316 (ratio 0.241), before GO"
        );
    }

    #[test]
    fn without_a_hold_messages_pass_through() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 1000);
        a.inner.machine.bus.messages.extend([msg(PREPARE), msg(2)]);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn tick_zero_binds_before_the_first_tick() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 0);
        assert!(!a.bound());
        a.tick().unwrap();
        assert!(a.bound());
    }
}
