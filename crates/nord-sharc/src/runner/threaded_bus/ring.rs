//! Pre-allocated single-producer single-consumer ring of per-tick frame entries: one per route of
//! the [`ThreadedBus`](super::ThreadedBus).
//!
//! An entry is the output of one pass of the producer node, already multiplied by the route gain,
//! tagged with the tick it was produced in. The producer fills a slot and publishes it with a
//! `Release` store of `tail`; the consumer reads the slot after an `Acquire` load of `tail` and
//! frees it with a `Release` store of `head`. Slot words are `AtomicU32` bit patterns of the `f32`
//! samples, so the ring needs no `unsafe` and no lock, and nothing allocates after
//! [`FrameRing::new`].
use crate::runner::audio_bus::Frame;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Why a push did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// The entry is in the ring.
    Done,
    /// Every slot is occupied: the consumer has not freed one yet, try again.
    Full,
    /// The entry is longer than a slot (`slot_frames`): a configuration error, retrying is useless.
    TooLong,
}

/// Why a pop did not give an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopErr {
    /// No entry published (the protocol of the worker makes this a bug, not a wait).
    Empty,
    /// The oldest entry is of another tick than the consumer expected.
    Tick { found: u64 },
}

/// The ring.
pub struct FrameRing {
    slots: usize,
    slot_frames: usize,
    /// `slots * slot_frames * 2` sample bit patterns.
    words: Vec<AtomicU32>,
    lens: Vec<AtomicU32>,
    ticks: Vec<AtomicU64>,
    /// Entries popped so far (written by the consumer only).
    head: AtomicU64,
    /// Entries pushed so far (written by the producer only).
    tail: AtomicU64,
}

impl FrameRing {
    /// A ring of `slots` entries (at least 1) of up to `slot_frames` frames each.
    pub fn new(slots: usize, slot_frames: usize) -> Self {
        let slots = slots.max(1);
        let slot_frames = slot_frames.max(1);
        let zeros = |n: usize| (0..n).map(|_| AtomicU32::new(0)).collect::<Vec<_>>();
        Self {
            slots,
            slot_frames,
            words: zeros(slots * slot_frames * 2),
            lens: zeros(slots),
            ticks: (0..slots).map(|_| AtomicU64::new(0)).collect(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
        }
    }

    /// Frames one slot holds.
    pub fn slot_frames(&self) -> usize {
        self.slot_frames
    }

    /// Entries waiting.
    #[cfg(test)]
    fn len(&self) -> usize {
        (self.tail.load(Ordering::Acquire) - self.head.load(Ordering::Acquire)) as usize
    }

    /// Producer side: whether a slot is free (the consumer only ever frees more).
    pub fn has_room(&self) -> bool {
        self.tail.load(Ordering::Relaxed) - self.head.load(Ordering::Acquire) < self.slots as u64
    }

    /// Producer side: publishes `gain * frames` as the entry of `tick` when a slot is free.
    /// `gain * x` is rounded to `f32` here, exactly as the single-thread bus rounds it before
    /// adding, so the consumer's sum is the same sum.
    pub fn try_push(&self, tick: u64, frames: &[Frame], gain: f32) -> Push {
        if frames.len() > self.slot_frames {
            return Push::TooLong;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        if tail - self.head.load(Ordering::Acquire) >= self.slots as u64 {
            return Push::Full;
        }
        let slot = (tail % self.slots as u64) as usize;
        let base = slot * self.slot_frames * 2;
        for (k, f) in frames.iter().enumerate() {
            self.words[base + 2 * k].store((gain * f[0]).to_bits(), Ordering::Relaxed);
            self.words[base + 2 * k + 1].store((gain * f[1]).to_bits(), Ordering::Relaxed);
        }
        self.lens[slot].store(frames.len() as u32, Ordering::Relaxed);
        self.ticks[slot].store(tick, Ordering::Relaxed);
        self.tail.store(tail + 1, Ordering::Release);
        Push::Done
    }

    /// Consumer side: pops the oldest entry, which must be of `tick`, and adds it sample by sample
    /// into `acc`, growing `acc` with zeros to the entry length first (the single-thread bus does
    /// the same per tick). `acc` must have capacity for `slot_frames` frames to stay
    /// allocation free.
    pub fn pop_add(&self, tick: u64, acc: &mut Vec<Frame>) -> Result<(), PopErr> {
        let head = self.head.load(Ordering::Relaxed);
        if head == self.tail.load(Ordering::Acquire) {
            return Err(PopErr::Empty);
        }
        let slot = (head % self.slots as u64) as usize;
        let found = self.ticks[slot].load(Ordering::Relaxed);
        if found != tick {
            return Err(PopErr::Tick { found });
        }
        let len = self.lens[slot].load(Ordering::Relaxed) as usize;
        if acc.len() < len {
            acc.resize(len, [0.0; 2]);
        }
        let base = slot * self.slot_frames * 2;
        for (k, a) in acc.iter_mut().take(len).enumerate() {
            a[0] += f32::from_bits(self.words[base + 2 * k].load(Ordering::Relaxed));
            a[1] += f32::from_bits(self.words[base + 2 * k + 1].load(Ordering::Relaxed));
        }
        self.head.store(head + 1, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn entries_come_out_in_order_scaled_and_added() {
        let r = FrameRing::new(2, 4);
        assert_eq!(r.len(), 0);
        assert_eq!(r.try_push(7, &[[1.0, 2.0], [3.0, 4.0]], 0.5), Push::Done);
        assert_eq!(r.try_push(8, &[[10.0, 20.0]], 1.0), Push::Done);
        assert_eq!(r.len(), 2);
        let mut acc = Vec::with_capacity(4);
        r.pop_add(7, &mut acc).unwrap();
        assert_eq!(acc, vec![[0.5, 1.0], [1.5, 2.0]]);
        // a second pop of the same tick would be the next entry: its tick is 8
        assert_eq!(r.pop_add(7, &mut acc), Err(PopErr::Tick { found: 8 }));
        let mut acc2 = Vec::new();
        r.pop_add(8, &mut acc2).unwrap();
        assert_eq!(acc2, vec![[10.0, 20.0]]);
        assert_eq!(r.pop_add(9, &mut acc2), Err(PopErr::Empty));
    }

    #[test]
    fn a_full_ring_refuses_until_the_consumer_frees_a_slot_and_slots_wrap() {
        let r = FrameRing::new(2, 2);
        assert_eq!(r.try_push(0, &[[1.0, 1.0]], 1.0), Push::Done);
        assert_eq!(r.try_push(1, &[[2.0, 2.0]], 1.0), Push::Done);
        assert_eq!(r.try_push(2, &[[3.0, 3.0]], 1.0), Push::Full);
        assert!(!r.has_room());
        let mut acc = Vec::new();
        r.pop_add(0, &mut acc).unwrap();
        assert!(r.has_room());
        assert_eq!(r.try_push(2, &[[3.0, 3.0]], 1.0), Push::Done, "wrapped");
        for t in 1..3 {
            let mut a = Vec::new();
            r.pop_add(t, &mut a).unwrap();
            assert_eq!(a, vec![[t as f32 + 1.0; 2]]);
        }
    }

    #[test]
    fn an_over_long_entry_is_refused_and_an_empty_entry_is_allowed() {
        let r = FrameRing::new(1, 1);
        assert_eq!(r.try_push(0, &[[0.0; 2]; 2], 1.0), Push::TooLong);
        assert_eq!(r.slot_frames(), 1);
        assert_eq!(r.try_push(0, &[], 1.0), Push::Done);
        let mut acc = Vec::new();
        r.pop_add(0, &mut acc).unwrap();
        assert!(acc.is_empty());
        let zero = FrameRing::new(0, 0);
        assert_eq!(zero.slot_frames(), 1, "clamped to a usable ring");
    }

    #[test]
    fn the_sum_of_two_entries_is_the_ordered_float_sum_of_the_single_thread_bus() {
        // 0.1 + 0.2 style rounding: the order of the adds is part of the result
        let a = FrameRing::new(1, 1);
        let b = FrameRing::new(1, 1);
        a.try_push(0, &[[0.1, 1e8]], 1.0);
        b.try_push(0, &[[0.2, 1.0]], 1.0);
        let mut acc = Vec::new();
        a.pop_add(0, &mut acc).unwrap();
        b.pop_add(0, &mut acc).unwrap();
        let mut want = [0.0f32; 2];
        want[0] += 1.0 * 0.1f32;
        want[0] += 1.0 * 0.2f32;
        want[1] += 1.0 * 1e8f32;
        want[1] += 1.0 * 1.0f32;
        assert_eq!(acc[0][0].to_bits(), want[0].to_bits());
        assert_eq!(acc[0][1].to_bits(), want[1].to_bits());
    }

    #[test]
    fn a_producer_and_a_consumer_thread_exchange_every_entry_in_order() {
        let r = Arc::new(FrameRing::new(3, 2));
        let n = 20_000u64;
        let p = {
            let r = r.clone();
            std::thread::spawn(move || {
                for t in 0..n {
                    let f = [[t as f32, -(t as f32)]];
                    while r.try_push(t, &f, 1.0) == Push::Full {
                        std::thread::yield_now();
                    }
                }
            })
        };
        for t in 0..n {
            let mut acc = Vec::with_capacity(2);
            loop {
                match r.pop_add(t, &mut acc) {
                    Ok(()) => break,
                    Err(PopErr::Empty) => std::thread::yield_now(),
                    Err(e) => panic!("{e:?}"),
                }
            }
            assert_eq!(acc, vec![[t as f32, -(t as f32)]]);
        }
        p.join().unwrap();
    }
}
