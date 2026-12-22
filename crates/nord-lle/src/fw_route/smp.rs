//! The SMP transmit units into both FX cores (D1106, `docs/research/lle-fx-routing.md` section 6).
//!
//! The SMP sends 20 words per interrupt. The FX receive ring of that serial port is eight 10 word
//! descriptors that alternate between FX core 1 and FX core 2, so the first half of a unit is FX
//! core 1's and the second half FX core 2's. One FX ring half holds two units.
//!
//! * VERIFIED (FX descriptors, [`rx_slots`]): the addresses, the width and the alternation.
//! * EMPIRICAL (firmware run, `lle-fx-routing.md` section 6): words 0..1 carry piano layer A and
//!   words 2..3 layer B.
//! * ASSUMED: the timing. The harness runs more SMP interrupts per FX pass than the two units a
//!   ring half holds (OQ89), so two evenly spaced units of the pass are delivered.

use super::desc::Desc;
use super::levels::{Levels, SMP_ROW};
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Frame};
use nord_sharc::runner::audio_bus_sy::SMP_UNIT_PORT;

/// VERIFIED (FX descriptors): words one receive descriptor takes, half a unit.
const SLOT_WORDS: u32 = 10;

/// The DM words of the two time slots of each FX ring half, the same on both FX cores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots(pub [[u32; 2]; 2]);

/// Reads the SMP receive ring of the FX image: eight 10 word 1D descriptors, FX core 1 and 2 in
/// turn at the same address. Anything else is an error.
pub fn rx_slots(fx: &[Desc]) -> Result<Slots, String> {
    let is_slot = |d: &&Desc| d.is_receive() && !d.is_2d() && d.xcnt == SLOT_WORDS;
    let found: Vec<&Desc> = fx.iter().filter(is_slot).collect();
    let bad = || {
        format!(
            "FX image: expected a ring of 8 {SLOT_WORDS} word receive units split over both \
             cores, found {} units",
            found.len()
        )
    };
    let mut at = *found.first().ok_or_else(bad)?;
    let first = at.at;
    let mut ring = Vec::new();
    for _ in 0..found.len() {
        let words = at.words();
        let &(core, dm) = words.first().ok_or_else(bad)?;
        let contiguous = (dm..).zip(&words).all(|(w, &x)| x == (core, w));
        if !contiguous {
            return Err(bad());
        }
        ring.push((core, dm));
        at = *found.iter().find(|d| d.at == at.next).ok_or_else(bad)?;
    }
    let split = ring.len() == 8
        && at.at == first
        && ring
            .as_chunks::<2>()
            .0
            .iter()
            .all(|p| p[0].0 == 0 && p[1].0 == 1 && p[0].1 == p[1].1);
    if !split {
        return Err(bad());
    }
    Ok(Slots([[ring[0].1, ring[2].1], [ring[4].1, ring[6].1]]))
}

pub(super) struct SmpFeed {
    /// Node index of the SMP chip.
    pub smp: usize,
    pub slots: Slots,
    /// Units (word pairs, 10 per unit) since the last FX core 1 pass.
    pub pending: Vec<Frame>,
}

/// Pairs of one unit.
const UNIT_PAIRS: usize = SLOT_WORDS as usize;

impl SmpFeed {
    /// Keeps the units of the pass the SMP just ran.
    pub fn collect(&mut self, nodes: &mut [Box<dyn BusNode>]) {
        self.pending
            .extend_from_slice(nodes[self.smp].port_output(SMP_UNIT_PORT));
    }

    /// Writes two of the pending units into ring half `half` of the FX cores.
    pub fn deliver(
        &mut self,
        half: usize,
        fx: [Option<usize>; 2],
        nodes: &mut [Box<dyn BusNode>],
        levels: &Levels,
    ) {
        let units = self.pending.as_chunks::<UNIT_PAIRS>().0;
        if units.is_empty() {
            return;
        }
        for (t, &dm) in self.slots.0[half].iter().enumerate() {
            let unit = units[t * units.len() / 2];
            let words: Vec<u32> = unit.iter().flatten().map(|x| x.to_bits()).collect();
            for (k, part) in words
                .as_chunks::<{ SLOT_WORDS as usize }>()
                .0
                .iter()
                .enumerate()
            {
                let Some(c) = fx[k].and_then(|n| nodes[n].core_mut()) else {
                    continue;
                };
                write(c, dm, part, levels, k);
            }
        }
        self.pending.clear();
    }
}

fn write(c: &mut Core, dm: u32, words: &[u32], levels: &Levels, core: usize) {
    for (a, &v) in (dm..).zip(words) {
        let _ = c.dm_write(a, v);
        levels.note(SMP_ROW, core, v);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::desc::{parse, tests::l2_with, CORE_SPAN};
    use super::*;

    /// The eight descriptor ring, after `skip` table entries: slots at DM 0x500/0x50A (ping) and
    /// 0x600/0x60A (pong).
    pub(crate) fn ring(skip: u32) -> Vec<[u32; 5]> {
        let at = |k: u32| 0x2000_4000 + 20 * (skip + k);
        [0x500u32, 0x50A, 0x600, 0x60A]
            .into_iter()
            .flat_map(|dm| [(0, dm), (1, dm)])
            .zip(0..)
            .map(|((core, dm), k)| {
                let addr = 0x2800_0000 + core * CORE_SPAN + 4 * dm;
                [at((k + 1) % 8), addr, 0x0004_4223, SLOT_WORDS, 4]
            })
            .collect()
    }

    fn table(d: &[[u32; 5]]) -> Vec<Desc> {
        parse(&l2_with(&d.iter().map(|x| &x[..]).collect::<Vec<_>>()))
    }

    #[test]
    fn the_ring_gives_two_time_slots_per_half() {
        let s = rx_slots(&table(&ring(0))).unwrap();
        assert_eq!(s, Slots([[0x500, 0x50A], [0x600, 0x60A]]));
    }

    #[test]
    fn a_ring_that_is_not_split_over_both_cores_is_refused() {
        let mut d = ring(0);
        d[1][1] = 0x2800_0000 + 4 * 0x500; // FX core 1 again
        assert!(rx_slots(&table(&d)).unwrap_err().contains("both"));
        assert!(rx_slots(&[]).unwrap_err().contains("found 0"));
    }
}
