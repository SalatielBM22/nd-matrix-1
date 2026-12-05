//! [`DelayLine`]: delivers the ARM messages sent inside a timer interrupt at the engine tick that
//! matches the time the ARM had waited, so the DSPs run their passes in between.
//!
//! The Rust ARM does the waits of a voice update (PREPARE to GO) inside one injected interrupt,
//! where no DSP runs. [`nord_arm::machine::system::Message::age`] is the tick word count the
//! interrupt had spent when the store happened (`Machine::irq_tick_step`); the line turns it into
//! engine ticks and keeps the order of the messages.

use nord_arm::machine::system::Message;
use std::collections::VecDeque;

/// Tick word counts that make one engine tick (`Clock`: one timer interrupt). EMPIRICAL: the SY
/// voice update of `sy-key` spends 134 counts between PREPARE and GO (`golden-audio.md` s14,
/// `irq_tick_step` 1) and Python spaces them 10 SY passes (about 11.06 ticks at 0.9042 passes per
/// tick) apart; 134 / 12 = 11.2 ticks = 10.1 passes. A fit to one gap: it names no hardware clock.
pub const AGE_PER_TICK: u32 = 12;

/// Messages waiting for their engine tick, in send order.
#[derive(Debug, Default)]
pub struct DelayLine {
    age_per_tick: u32,
    queue: VecDeque<(u64, Message)>,
}

impl DelayLine {
    pub fn new(age_per_tick: u32) -> Self {
        Self {
            age_per_tick: age_per_tick.max(1),
            queue: VecDeque::new(),
        }
    }

    /// Takes `m`, sent during engine tick `now`; it is due `age / age_per_tick` ticks later and
    /// never before a message sent earlier.
    pub fn push(&mut self, now: u64, m: Message) {
        let wait = u64::from(m.age / self.age_per_tick);
        let last = self.queue.back().map_or(0, |(due, _)| *due);
        self.queue.push_back(((now + wait).max(last), m));
    }

    /// Moves the messages due at tick `now` into `out`, in order.
    pub fn release(&mut self, now: u64, out: &mut Vec<Message>) {
        while self.queue.front().is_some_and(|(due, _)| *due <= now) {
            out.extend(self.queue.pop_front().map(|(_, m)| m));
        }
    }

    /// Messages still waiting.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(word2: u32, age: u32) -> Message {
        Message {
            path: 1,
            comm: 3,
            word1: 0x92414,
            word2,
            pc: 0,
            age,
        }
    }

    fn words(out: &[Message]) -> Vec<u32> {
        out.iter().map(|m| m.word2).collect()
    }

    #[test]
    fn a_message_without_age_passes_at_once() {
        let mut d = DelayLine::new(12);
        d.push(5, msg(1, 0));
        let mut out = Vec::new();
        d.release(5, &mut out);
        assert_eq!(words(&out), [1]);
        assert!(d.is_empty());
    }

    #[test]
    fn age_becomes_ticks_and_the_time_is_the_ages_difference() {
        let mut d = DelayLine::new(12);
        for (w, age) in [(1, 14), (2, 148)] {
            d.push(100, msg(w, age));
        }
        let mut out = Vec::new();
        d.release(100, &mut out);
        assert!(out.is_empty(), "age 14 is still under one tick");
        d.release(101, &mut out);
        assert_eq!(words(&out), [1], "14 / 12 = 1 tick");
        out.clear();
        d.release(111, &mut out);
        assert!(out.is_empty());
        d.release(112, &mut out);
        assert_eq!(words(&out), [2], "148 / 12 = 12 ticks after the send");
    }

    #[test]
    fn a_later_message_never_overtakes_a_waiting_one() {
        let mut d = DelayLine::new(12);
        d.push(10, msg(1, 120));
        d.push(11, msg(2, 0));
        let mut out = Vec::new();
        d.release(11, &mut out);
        assert!(out.is_empty());
        d.release(20, &mut out);
        assert_eq!(words(&out), [1, 2], "order of sending");
    }

    #[test]
    fn a_zero_scale_is_taken_as_one_count_per_tick() {
        let mut d = DelayLine::new(0);
        d.push(0, msg(1, 3));
        let mut out = Vec::new();
        d.release(2, &mut out);
        assert!(out.is_empty());
        d.release(3, &mut out);
        assert_eq!(d.len(), 0);
        assert_eq!(words(&out), [1]);
    }
}
