//! The SY's serial receive of its pitch table (D1149, `docs/research/sy-pitch-sport3.md`). The
//! engine installs it ([`install`]) whenever the SY and the three synth voice cores are loaded;
//! `--legacy-sy-two-isrs` ([`nord_sharc::runner::sy_rate`]) leaves it off.
//!
//! Each synth voice core writes the pitch word of voice `v`, as `FPACK`, to word `v` of the
//! transmit buffer of the pass (`DM(0xB2EF4)` names it). The SY's serial port 3 receives the
//! three buffers into the table `DM(0x9354A + voice)` through two DMA rings: port B keeps 16
//! words from slot 0 and discards 24, port A keeps 32 from slot 16 and discards 8.
//!
//! * VERIFIED (SY memory, checked at start-up by [`check_rx`]): the two receive rings.
//! * VERIFIED (transmit descriptors of the images): 40 words from `pno2`, 16 from `org1` and 24
//!   from `org2`, at `DM(0xB0050)` / `DM(0xC0050)`.
//! * EMPIRICAL (word counts 40 + 40 and an LLE chord that lands in key order): `pno2` feeds port
//!   B, `org1` then `org2` feed port A.
//! * ASSUMED: the timing. The buffers are copied before each SY pass, with no serial delay.

use crate::engine::ChipNode;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{AudioBus, BusNode, PassHook};
use nord_sharc::runner::sy_rate::legacy_sy_two_isrs;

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
/// EMPIRICAL (module note): the words kept of each voice core, one per voice.
const KEPT: u32 = 16;
/// `(node, first table slot, words kept)`. EMPIRICAL (module note).
pub const SOURCES: [(&str, u32, u32); 3] = [
    ("pno2", 0, KEPT),
    ("org1", KEPT, KEPT),
    ("org2", 2 * KEPT, KEPT),
];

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
struct PitchFeed {
    sy: usize,
    sources: Vec<(usize, u32, u32)>,
}

impl PitchFeed {
    /// Copies the voice cores' pitch words into the SY table. A core that has not set up its
    /// buffer pointer yet sends nothing. No heap allocation: this runs before every SY pass.
    fn deliver(&self, nodes: &mut [Box<dyn BusNode>]) {
        for &(node, first, count) in &self.sources {
            let Some(c) = nodes[node].core_mut() else {
                continue;
            };
            let base = c.dm_read(TX_BUFFER_PTR).unwrap_or(0);
            if !TX_BUFFERS.contains(&base) {
                continue;
            }
            let mut words = [0u32; KEPT as usize];
            let words = &mut words[..count as usize];
            for (at, word) in (base..).zip(words.iter_mut()) {
                *word = c.dm_read(at).unwrap_or(0);
            }
            nodes[self.sy].write_dm(TABLE + first, words);
        }
    }
}

impl PassHook for PitchFeed {
    fn before(&mut self, node: usize, nodes: &mut [Box<dyn BusNode>]) {
        if node == self.sy {
            self.deliver(nodes);
        }
    }
}

/// Where the chips of the link sit in `names`: the SY and every entry of [`SOURCES`].
fn find(names: &[String]) -> Option<PitchFeed> {
    let at = |n: &str| names.iter().position(|x| x == n);
    Some(PitchFeed {
        sy: at("sy")?,
        sources: SOURCES
            .iter()
            .map(|&(name, first, count)| Some((at(name)?, first, count)))
            .collect::<Option<_>>()?,
    })
}

/// The link over the chips `names`, when they are all there, two SY interrupts per pass are not
/// asked for and the SY node `sy` gives out has the serial port 3 rings this link stands for.
fn link<'a>(
    names: &[String],
    sy: impl FnOnce(usize) -> &'a mut dyn BusNode,
) -> Option<Result<PitchFeed, String>> {
    if legacy_sy_two_isrs() {
        return None;
    }
    let feed = find(names)?;
    let checked = match sy(feed.sy).core_mut() {
        Some(core) => check_rx(core),
        None => Err("the SY node has no core".into()),
    };
    Some(checked.map(|()| feed))
}

/// Whether the engine over `chips` will link the voice cores to the SY, so that the firmware's
/// own pitch entry reaches it and no stand-in is needed.
pub fn links(chips: &mut [ChipNode]) -> bool {
    let names: Vec<String> = chips.iter().map(|c| c.name.clone()).collect();
    matches!(link(&names, |i| chips[i].node.as_mut()), Some(Ok(_)))
}

/// Installs the link on `bus` (nodes named `names`); `true` when it is on. An SY image whose
/// rings differ keeps it off with a warning, as its table would be somewhere else.
pub fn install(bus: &mut AudioBus, names: &[String]) -> bool {
    match link(names, |i| bus.nodes_mut()[i].as_mut()) {
        None => false,
        Some(Err(e)) => {
            eprintln!("SY pitch link off: {e}");
            false
        }
        Some(Ok(feed)) => {
            bus.set_link_hook(Some(Box::new(feed)));
            true
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nord_sharc::runner::audio_bus::Frame;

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

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    /// A node that is only its core memory, optionally with the receive rings of an SY image.
    struct Mem(Core);

    impl BusNode for Mem {
        fn in_frames(&self) -> usize {
            0
        }
        fn core_mut(&mut self) -> Option<&mut Core> {
            Some(&mut self.0)
        }
        fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
            Ok(vec![])
        }
    }

    const ALL: [&str; 4] = ["pno2", "org1", "org2", "sy"];

    fn bus(rings: bool) -> AudioBus {
        let nodes = ALL
            .iter()
            .map(|&n| {
                let mut c = blank();
                if rings && n == "sy" {
                    put_rings(&mut c);
                }
                Box::new(Mem(c)) as Box<dyn BusNode>
            })
            .collect();
        AudioBus::new(nodes, vec![]).unwrap()
    }

    fn chips(n: &[&str], rings: bool) -> Vec<ChipNode> {
        n.iter()
            .enumerate()
            .map(|(i, &name)| {
                let mut c = blank();
                if rings && name == "sy" {
                    put_rings(&mut c);
                }
                ChipNode {
                    comm: i as u8,
                    core: 0,
                    name: name.into(),
                    node: Box::new(Mem(c)),
                }
            })
            .collect()
    }

    #[test]
    fn the_link_needs_the_sy_its_rings_and_all_three_voice_cores() {
        assert!(links(&mut chips(&ALL, true)));
        assert!(!links(&mut chips(&ALL, false)), "another image");
        for missing in ALL {
            let some: Vec<_> = ALL.into_iter().filter(|&n| n != missing).collect();
            assert!(!links(&mut chips(&some, true)), "{missing}");
        }
    }

    #[test]
    fn an_installed_link_fills_the_table_before_the_sy_pass() {
        for rings in [false, true] {
            let mut b = bus(rings);
            assert_eq!(install(&mut b, &names(&ALL)), rings);
            for (node, value) in [(0, 0x62C), (1, 0x4E6), (2, 0xC58)] {
                let c = b.nodes_mut()[node].core_mut().unwrap();
                c.dm_write(TX_BUFFER_PTR, TX_BUFFERS[1]).unwrap();
                c.dm_write(TX_BUFFERS[1] + 2, value).unwrap();
            }
            b.run(1).unwrap();
            let sy = b.nodes_mut()[3].core_mut().unwrap();
            for (slot, v) in [(2, 0x62C), (18, 0x4E6), (34, 0xC58)] {
                let want = if rings { v } else { 0 };
                assert_eq!(sy.dm_read(TABLE + slot), Ok(want), "rings={rings} {slot}");
            }
        }
    }

    #[test]
    fn a_core_without_a_buffer_pointer_sends_nothing() {
        let mut b = bus(true);
        assert!(install(&mut b, &names(&ALL)));
        let sy = b.nodes_mut()[3].core_mut().unwrap();
        sy.dm_write(TABLE, 7).unwrap();
        b.run(1).unwrap();
        assert_eq!(b.nodes_mut()[3].core_mut().unwrap().dm_read(TABLE), Ok(7));
    }
}
