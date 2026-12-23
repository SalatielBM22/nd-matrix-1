//! [`BindAtArm`]: an [`Arm0`] that binds its library sample at a chosen tick instead of right
//! after the boot (`tools/arm_dsp_live.py` binds after its 400 tick idle phase, so the recall has
//! settled and the ARM has already sent its program-load messages).

use crate::arm::{Arm0, ArmHost, ArmTierStats};
use crate::irq_delay::{DelayLine, AGE_PER_TICK};
use crate::sample_bind::bind_samples;
use crate::sample_sty::send_sty;
use crate::sound_bind::PianoLayer;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;
use nord_core::sinc::step_join::{entry_for_key, standin_entry_for_key};
use nord_sharc::runner::sy_rate::legacy_sy_two_isrs;

/// The stand-in's pitch entry of `key`: the firmware's `FPACK` of the pitch word, or half that
/// ratio with `legacy` (two SY interrupts per pass, ASSUMED, `standin_entry_for_key`).
fn pitch_entry_for(key: u8, legacy: bool) -> u16 {
    if legacy {
        standin_entry_for_key(i32::from(key))
    } else {
        entry_for_key(i32::from(key))
    }
}

/// Runs `inner`, calling [`bind_samples`] once before tick number `at` (0 = before the first).
pub struct BindAtArm {
    pub inner: Arm0,
    sample: Vec<u8>,
    at: u64,
    ticks: u64,
    done: bool,
    /// The bind's error, kept so the engine run fails with it.
    error: Option<String>,
    /// Delays the messages sent inside an interrupt by the time the ARM waited there.
    delay: Option<DelayLine>,
    /// Key of the last note on (for the pitch entry), and whether to write the entry at GO.
    key: Option<u8>,
    pitch_entry: bool,
    /// Send the `sty` tables of the bound sample (`sample_sty`).
    sty: bool,
}

impl crate::fx_install_at::HasMachine for BindAtArm {
    fn machine_mut(&mut self) -> &mut nord_arm::machine::Machine {
        &mut self.inner.machine
    }
}

/// SY comm number and the voice PREPARE state word (tests only) (`DspReturn`, `docs/research/sy-live-chip.md`).
const SY_COMM: u8 = 3;
#[cfg(test)]
const PREPARE: u32 = 0x1C_07CD;
/// GO state word, voice 0 state address `0x92414` and the pitch entry word of slot 0 (lane x,
/// `DM(0x9354A)`, low half): `sy-pitch-entry-writer.md` s2.
const GO: u32 = 0x1C_084C;
const STATE_WORD0: u32 = 0x92414;
const PITCH_ENTRY0: u32 = 0x9354A;
/// Tick word counts per read inside an interrupt (`Machine::irq_tick_step`). ASSUMED: the real
/// timer counts inside the handler. Message delays scale with it (`Message::age`, `golden-audio.md` s14).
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
            delay: None,
            key: None,
            pitch_entry: false,
            sty: false,
        }
    }

    /// After the bind, applies the sample's `sty` struct and sends its DSP tables (`sample_sty`).
    pub fn with_sty(mut self) -> Self {
        self.sty = true;
        self
    }

    /// Writes the SY pitch entry `e` of slot 0 just before the GO of voice 0, from the last note on
    /// ([`pitch_entry_for`]). ASSUMED stand-in for runs without the voice cores, whose link to the
    /// SY (`crate::sy_pitch`) sends the entry itself.
    pub fn with_pitch_entry(mut self) -> Self {
        self.pitch_entry = true;
        self
    }

    /// Delivers the messages the ARM sends inside a timer interrupt at the engine tick that
    /// matches the time it had waited there ([`DelayLine`], [`AGE_PER_TICK`]), so the DSPs run
    /// their passes between a voice PREPARE and its GO as they do on the board. Replaces the fixed
    /// PREPARE hold: the gap is whatever the ARM's own wait loops spend (`Message::age`). The ARM
    /// does not read DSP results during these waits (its loops read the tick word and the SPI
    /// words), so only the delivery time of its messages needs the DSP progress.
    pub fn with_irq_delay(mut self) -> Self {
        self.delay = Some(DelayLine::new(AGE_PER_TICK));
        self
    }

    /// The messages the SY may see now.
    fn ready(&mut self, out: &mut Vec<Message>) {
        let Some(d) = &mut self.delay else {
            self.inner.take_messages(out);
            return;
        };
        let mut fresh = Vec::new();
        self.inner.take_messages(&mut fresh);
        for m in fresh {
            d.push(self.ticks, m);
        }
        d.release(self.ticks, out);
    }
    /// `true` once the bind ran (successfully or not).
    pub fn bound(&self) -> bool {
        self.done
    }
}

/// The `sty` step after a bind: nothing unless `on`; an error when no layer took the sample, so a
/// run that traced nothing does not look like a run with no readers.
fn apply_sty(m: &mut nord_arm::machine::Machine, on: bool, layers: &[u32]) -> Result<(), String> {
    match (on, layers) {
        (false, _) => Ok(()),
        (true, []) => Err("sty: no layer of this program has the SAMPLE flag".into()),
        (true, _) => send_sty(m, layers),
    }
}

impl ArmHost for BindAtArm {
    fn tick(&mut self) -> Result<(), String> {
        if !self.done && self.ticks >= self.at {
            self.done = true;
            let sty = self.sty;
            let machine = &mut self.inner.machine;
            let bound = bind_samples(machine, &self.sample)
                .and_then(|report| apply_sty(machine, sty, &report.layers));
            if let Err(e) = bound {
                self.error = Some(format!("sample bind at tick {}: {e}", self.ticks));
            }
            // an explicit step chosen before the bind (`lle_engine_run --irq-tick-step N`) stays
            if self.inner.machine.irq_tick_step == 0 {
                self.inner.machine.irq_tick_step = IRQ_TICK_STEP;
            }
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
                        word2: u32::from(pitch_entry_for(key, legacy_sy_two_isrs())),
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

    #[test]
    fn the_stand_in_entry_is_the_firmwares_unless_two_interrupts_are_asked_for() {
        // FPACK of the pitch word of key 60, and half that ratio
        assert_eq!(pitch_entry_for(60, false), 0x062C);
        assert_eq!(pitch_entry_for(60, true), 0x0316);
    }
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
            age: 0,
        }
    }

    #[test]
    fn messages_sent_late_in_an_interrupt_wait_for_the_time_it_spent() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 1000).with_irq_delay();
        a.inner.machine.bus.messages.extend([
            Message {
                age: 14,
                ..msg(PREPARE)
            },
            Message {
                age: 14 + 2 * AGE_PER_TICK,
                ..msg(2)
            },
            msg(3),
        ]);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert!(out.is_empty(), "nothing is due in the tick it was sent");
        a.tick().unwrap();
        a.take_messages(&mut out);
        assert_eq!(out.iter().map(|m| m.word2).collect::<Vec<_>>(), [PREPARE]);
        out.clear();
        a.tick().unwrap();
        a.take_messages(&mut out);
        assert!(out.is_empty(), "age 14 + 2 ticks is due at tick 3");
        a.tick().unwrap();
        a.take_messages(&mut out);
        assert_eq!(
            out.iter().map(|m| m.word2).collect::<Vec<_>>(),
            [2, 3],
            "in order, the later message did not overtake"
        );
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
            [(0x92414, 1), (0x9354A, 0x62C), (0x92414, GO)],
            "key 60 is the entry 0x62C (ratio 0.482), before GO"
        );
    }

    #[test]
    fn without_a_delay_messages_pass_through() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 1000);
        a.inner.machine.bus.messages.extend([msg(PREPARE), msg(2)]);
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn sty_is_sent_only_when_asked_and_its_failures_reach_tick() {
        let mut m = Machine::new();
        assert_eq!(apply_sty(&mut m, false, &[]), Ok(()));
        assert!(apply_sty(&mut m, true, &[])
            .unwrap_err()
            .contains("SAMPLE flag"));
        assert!(apply_sty(&mut m, true, &[0])
            .unwrap_err()
            .contains("layer 0"));

        // this machine flags no layer, so the bind succeeds and only the `sty` step fails
        BindAtArm::new(arm(), vec![0; 64], 0).tick().unwrap();
        let mut a = BindAtArm::new(arm(), vec![0; 64], 0).with_sty();
        assert!(a.tick().unwrap_err().contains("SAMPLE flag"));
        assert!(a.tick().is_err(), "the error stays");
    }

    #[test]
    fn tick_zero_binds_before_the_first_tick() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 0);
        assert!(!a.bound());
        a.tick().unwrap();
        assert!(a.bound());
    }

    #[test]
    fn the_bind_keeps_a_tick_step_chosen_before_it_and_defaults_to_one() {
        let mut a = BindAtArm::new(arm(), vec![0; 64], 0);
        a.inner.machine.irq_tick_step = 3;
        a.tick().unwrap();
        assert_eq!(
            a.inner.machine.irq_tick_step, 3,
            "an explicit step survives the bind"
        );
        let mut d = BindAtArm::new(arm(), vec![0; 64], 0);
        assert_eq!(d.inner.machine.irq_tick_step, 0);
        d.tick().unwrap();
        assert_eq!(
            d.inner.machine.irq_tick_step, IRQ_TICK_STEP,
            "the default is unchanged"
        );
    }
}
