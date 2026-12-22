//! The SY's serial receive of its pitch table (`docs/research/sy-pitch-sport3.md`). Opt-in
//! ([`super::Plan::sy_pitch`], `lle_engine_run --sy-pitch-link`).
//!
//! Each synth voice core writes the pitch word of voice `v`, as `FPACK`, to word `v` of the
//! transmit buffer of the pass (`DM(0xB2EF4)` names it). The SY's serial port 3 receives the
//! three buffers into the table `DM(0x9354A + voice)` through two DMA rings: port B keeps 16
//! words from slot 0 and discards 24, port A keeps 32 from slot 16 and discards 8. While the link
//! is on, the SY runs one audio interrupt per pass, as each interrupt renders two frames
//! (`nord_core::sinc::step_join::FRAMES_PER_SY_INTERRUPT`).
//!
//! * VERIFIED (SY memory, checked at start-up by [`check_rx`]): the two receive rings.
//! * VERIFIED (transmit descriptors of the images): 40 words from `pno2`, 16 from `org1` and 24
//!   from `org2`, at `DM(0xB0050)` / `DM(0xC0050)`.
//! * EMPIRICAL (word counts 40 + 40 and an LLE chord that lands in key order): `pno2` feeds port
//!   B, `org1` then `org2` feed port A.
//! * ASSUMED: the timing. The buffers are copied before each SY pass, with no serial delay.

use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::BusNode;

/// VERIFIED (SY audio interrupt, `0x1C0679`): the pitch table, one word per voice.
pub const TABLE: u32 = 0x9_354A;
/// VERIFIED (voice code of the three cores): the pointer to this pass's pitch transmit words.
pub const TX_BUFFER_PTR: u32 = 0xB_2EF4;
/// VERIFIED (transmit descriptors): the two halves of the voice cores' transmit ring.
pub const TX_BUFFERS: [u32; 2] = [0xB_0050, 0xC_0050];
/// VERIFIED (SY start-up, writes to `CPSP3A` / `CPSP3B`): the first descriptor of each port.
const HEADS: [u32; 2] = [0x9_35C5, 0x9_35CD];
/// VERIFIED (same memory): `(index, modifier, count)` of the two descriptors of each ring.
const RINGS: [[(u32, u32, u32); 2]; 2] = [
    [(0x9_355A, 1, 32), (0x9_3582, 0, 8)],
    [(TABLE, 1, 16), (0x9_3583, 0, 24)],
];
/// `(node, first table slot, words kept)`. EMPIRICAL (module note).
pub const SOURCES: [(&str, u32, u32); 3] = [("pno2", 0, 16), ("org1", 16, 16), ("org2", 32, 16)];

/// Checks that the SY's port 3 rings are the ones this link stands for.
pub fn check_rx(sy: &mut Core) -> Result<(), String> {
    for (head, ring) in HEADS.into_iter().zip(RINGS) {
        let mut at = head;
        for (index, modifier, count) in ring {
            // a descriptor pointer names the index word; count and next pointer lie below it
            let mut word = |k: u32| sy.dm_read(at - k).unwrap_or(0);
            if (word(0), word(1), word(2)) != (index, modifier, count) {
                return Err(format!(
                    "SY image: the serial port 3 descriptor at {at:#x} is not the pitch ring"
                ));
            }
            at = word(3);
        }
        if at != head {
            return Err(format!(
                "SY image: the serial port 3 ring at {head:#x} does not close"
            ));
        }
    }
    Ok(())
}

/// The link: the SY node and the node index, first slot and word count of each voice core.
pub(super) struct PitchFeed {
    pub sy: usize,
    pub sources: Vec<(usize, u32, u32)>,
}

impl PitchFeed {
    /// Copies the voice cores' pitch words into the SY table. A core that has not set up its
    /// buffer pointer yet sends nothing.
    pub fn deliver(&self, nodes: &mut [Box<dyn BusNode>]) {
        for &(node, first, count) in &self.sources {
            let Some(c) = nodes[node].core_mut() else {
                continue;
            };
            let base = c.dm_read(TX_BUFFER_PTR).unwrap_or(0);
            if !TX_BUFFERS.contains(&base) {
                continue;
            }
            let words: Vec<u32> = (0..count)
                .map(|k| c.dm_read(base + k).unwrap_or(0))
                .collect();
            let Some(sy) = nodes[self.sy].core_mut() else {
                return;
            };
            for (slot, w) in (TABLE + first..).zip(words) {
                let _ = sy.dm_write(slot, w);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn blank() -> Core {
        Core::new(&vec![0u8; 0x24_0000])
    }

    /// Writes the two receive rings into `sy` as the image holds them.
    pub(crate) fn put_rings(sy: &mut Core) {
        for (head, ring) in HEADS.into_iter().zip(RINGS) {
            for (i, (index, modifier, count)) in ring.into_iter().enumerate() {
                let at = head + 4 * i as u32;
                let next = head + 4 * ((i as u32 + 1) % 2);
                for (k, v) in [index, modifier, count, next].into_iter().enumerate() {
                    sy.dm_write(at - k as u32, v).unwrap();
                }
            }
        }
    }

    #[test]
    fn the_rings_of_the_image_pass_and_any_other_layout_is_refused() {
        let mut sy = blank();
        assert!(check_rx(&mut sy).unwrap_err().contains("pitch ring"));
        put_rings(&mut sy);
        check_rx(&mut sy).unwrap();
        sy.dm_write(HEADS[1] - 2, 15).unwrap();
        assert!(check_rx(&mut sy).is_err());
        put_rings(&mut sy);
        sy.dm_write(HEADS[0] + 4 - 3, HEADS[1]).unwrap();
        assert!(check_rx(&mut sy).unwrap_err().contains("close"));
    }

    #[test]
    fn the_kept_words_fill_slots_zero_to_forty_seven_without_gaps() {
        let mut next = 0;
        for (_, first, count) in SOURCES {
            assert_eq!(first, next);
            next += count;
        }
        assert_eq!(next, RINGS[0][0].2 + RINGS[1][0].2);
        assert_eq!(TABLE + RINGS[1][0].2, RINGS[0][0].0);
    }
}
