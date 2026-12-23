//! The SY frame into the tone cores (D1106, `docs/research/lle-fx-routing.md` section 5).
//!
//! The SY chip sends its 240 word frame as six 40 word slices. Each of the three synth voice cores
//! (PNO core 2, ORG core 1, ORG core 2) receives two of them in one 80 word ring, one word of each
//! in turn: the first slice holds the plain sample of a voice (two words, left and right), the
//! second the same voice in a packed form that the voice code unpacks.
//!
//! * VERIFIED (SY memory, checked at start-up by [`check_tx`]): six transmit channels, 40 words
//!   each, at slices `0..6` of the frame at `DM(0x932CA)` and of its ping-pong twin.
//! * VERIFIED (descriptors of the images, [`rx_rings`]): one 80 word receive ring per synth core.
//! * EMPIRICAL (firmware run, `lle-fx-routing.md` section 5.2): voice `v` of core `c` is at frame
//!   word `80 c + 2 v`, with `c` = 0, 1, 2 for `pno2`, `org1`, `org2`.
//! * ASSUMED: the timing. The frame the SY model last wrote is delivered to both ring halves before
//!   each tone pass. The SY writes one (two samples) per pass, so none is lost; with
//!   `--legacy-sy-two-isrs` it writes two and only the newer one is heard.

use super::desc::{Desc, CORE_SPAN};
use super::levels::{Levels, SY_ROW};
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::BusNode;

/// VERIFIED (`sharc_live` SY tap, `live_sy.rs`): the SY keeps the address of the frame it fills here.
const FRAME_PTR: u32 = 0x9_3590;
/// VERIFIED (SY transmit descriptors, [`check_tx`]): the two frames the transmit channels send.
const FRAMES: [u32; 2] = [0x9_32CA, 0x9_33BA];
/// VERIFIED (same): the transfer descriptors `[next, count, modifier, index]` lie here.
const TCBS: std::ops::Range<u32> = 0x9_3592..0x9_35C2;
/// VERIFIED (same): words one channel sends per frame.
pub const SLICE: u32 = 0x28;
/// VERIFIED (same): words of one tone core receive unit, two slices.
pub const RING_WORDS: u32 = 2 * SLICE;

/// The synth voice cores in frame order (core `k` gets slices `2 k` and `2 k + 1`), with the image
/// directory and core that hold the receive ring. EMPIRICAL (module note).
pub const CONSUMERS: [(&str, &str, usize); 3] =
    [("pno2", "PNO", 1), ("org1", "ORG", 0), ("org2", "ORG", 1)];

/// One synth core's receive ring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    /// Node name of the receiver.
    pub dest: &'static str,
    /// Which pair of SY slices it takes, `0..3`.
    pub pair: u32,
    /// The DM word each ring half starts at.
    pub halves: [u32; 2],
}

/// Start words of the 80 word 1D receive rings on `core`.
fn starts(descs: &[Desc], core: usize) -> Vec<[u32; 2]> {
    let start = |d: &Desc| -> Option<u32> {
        let w = d.words();
        let &(c, first) = w.first()?;
        let contiguous = w
            .iter()
            .enumerate()
            .all(|(i, &x)| x == (core, first + i as u32));
        (c == core && contiguous && w.len() == RING_WORDS as usize).then_some(first)
    };
    let mut out: Vec<[u32; 2]> = Vec::new();
    for d in descs {
        if d.is_2d() || !d.is_receive() || out.iter().any(|h| Some(h[1]) == start(d)) {
            continue;
        }
        let Some(next) = descs.iter().find(|n| n.at == d.next && n.next == d.at) else {
            continue;
        };
        if let (Some(a), Some(b)) = (start(d), start(next)) {
            out.push([a, b]);
        }
    }
    out
}

/// The receive rings of the three synth cores. `tone` gives the descriptors of an image directory.
/// A core without exactly one such ring is an error.
pub fn rx_rings(tone: &dyn Fn(&str) -> Vec<Desc>) -> Result<Vec<Ring>, String> {
    CONSUMERS
        .iter()
        .zip(0..)
        .map(|(&(dest, dir, core), pair)| {
            let found = starts(&tone(dir), core);
            match found[..] {
                [halves] if halves.iter().all(|&h| h + RING_WORDS < CORE_SPAN) => {
                    Ok(Ring { dest, pair, halves })
                }
                _ => Err(format!(
                    "{dir} image: expected one {RING_WORDS} word receive ring on core {}, found {}",
                    core + 1,
                    found.len()
                )),
            }
        })
        .collect()
}

/// Checks that the SY transmit descriptors in the chip's memory are the six slices of both frames,
/// so another image is refused instead of being read at the wrong words.
pub fn check_tx(sy: &mut Core) -> Result<(), String> {
    let words: Vec<u32> = TCBS.map(|a| sy.dm_read(a).unwrap_or(0)).collect();
    // `[next, count, modifier, index]`, `next` naming the last word of another descriptor
    let mut sent: Vec<u32> = words
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|t| TCBS.contains(&t[0]) && t[1] == SLICE && t[2] == 1)
        .map(|t| t[3])
        .collect();
    sent.sort_unstable();
    let mut want: Vec<u32> = FRAMES
        .iter()
        .flat_map(|&f| (0..6).map(move |n| f + n * SLICE))
        .collect();
    want.sort_unstable();
    if sent == want {
        Ok(())
    } else {
        Err(format!(
            "SY image: its transmit descriptors are not six {SLICE} word slices of the two frames"
        ))
    }
}

/// The frame the SY last wrote, as the start word of its slices; `None` before the chip set it.
pub fn frame(sy: &mut Core) -> Option<u32> {
    sy.dm_read(FRAME_PTR).ok().filter(|&a| a != 0)
}

/// The words of `ring`'s unit: the two slices of its pair, one word of each in turn.
pub fn unit(sy: &mut Core, frame: u32, ring: &Ring) -> Vec<u32> {
    let base = frame + ring.pair * RING_WORDS;
    (0..SLICE)
        .flat_map(|i| [base + i, base + SLICE + i])
        .map(|a| sy.dm_read(a).unwrap_or(0))
        .collect()
}

pub(super) struct SyFeed {
    /// Node index of the SY chip.
    pub sy: usize,
    /// `(node index, ring)` of each synth core.
    pub rings: Vec<(usize, Ring)>,
}

impl SyFeed {
    /// Before the pass of a synth core, writes the newest frame into both halves of its ring.
    pub fn feed(&self, node: usize, nodes: &mut [Box<dyn BusNode>], levels: &Levels) {
        let Some((_, ring)) = self.rings.iter().find(|r| r.0 == node) else {
            return;
        };
        let Some(c) = nodes[self.sy].core_mut() else {
            return;
        };
        let Some(at) = frame(c) else { return };
        let words = unit(c, at, ring);
        let Some(c) = nodes[node].core_mut() else {
            return;
        };
        for half in ring.halves {
            for (dm, &v) in (half..).zip(&words) {
                let _ = c.dm_write(dm, v);
            }
        }
        for &v in words.iter().step_by(2) {
            levels.note(SY_ROW + ring.pair as usize, 0, v);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::desc::{parse, tests::l2_with};
    use super::*;
    use nord_sharc::core::Core;

    fn blank() -> Core {
        Core::new(&vec![0u8; 0x24_0000])
    }

    /// An L2 image with one 80 word receive ring per core in `cores`, at DM 0x300 and 0x400.
    pub(crate) fn rx_l2(cores: &[u32]) -> Vec<u8> {
        let mut d: Vec<[u32; 5]> = Vec::new();
        for c in cores {
            let k = d.len() as u32;
            let at = |n: u32| 0x2000_4000 + 20 * n;
            let base = 0x2800_0000 + c * CORE_SPAN;
            for (j, dm) in [0x300u32, 0x400].into_iter().enumerate() {
                let next = at(k + 1 - j as u32);
                d.push([next, base + 4 * dm, 0x0004_4223, RING_WORDS, 4]);
            }
        }
        l2_with(&d.iter().map(|x| &x[..]).collect::<Vec<_>>())
    }

    /// Writes the transmit descriptors of the six slices into `sy`.
    pub(crate) fn put_tcbs(sy: &mut Core) {
        let channels = (0..6u32).flat_map(|n| FRAMES.map(|f| f + n * SLICE));
        for (k, index) in channels.enumerate() {
            let at = TCBS.start + 4 * k as u32;
            for (i, v) in [at + 3, SLICE, 1, index].into_iter().enumerate() {
                sy.dm_write(at + i as u32, v).unwrap();
            }
        }
    }

    #[test]
    fn each_synth_core_takes_its_ring_and_pair_of_slices() {
        let tone = |dir: &str| parse(&rx_l2(if dir == "ORG" { &[0, 1] } else { &[1] }));
        let r = rx_rings(&tone).unwrap();
        assert_eq!(
            r.iter().map(|x| (x.dest, x.pair)).collect::<Vec<_>>(),
            [("pno2", 0), ("org1", 1), ("org2", 2)]
        );
        assert!(r.iter().all(|x| x.halves == [0x300, 0x400]));
    }

    #[test]
    fn a_core_without_its_ring_is_an_error() {
        let only_pno = |dir: &str| {
            if dir == "PNO" {
                parse(&rx_l2(&[1]))
            } else {
                Vec::new()
            }
        };
        let err = rx_rings(&only_pno).unwrap_err();
        assert!(
            err.contains("ORG image") && err.contains("found 0"),
            "{err}"
        );
    }

    #[test]
    fn the_unit_alternates_the_plain_and_the_packed_slice() {
        let mut sy = blank();
        for i in 0..6 * SLICE {
            sy.dm_write(FRAMES[0] + i, 1000 + i).unwrap();
        }
        sy.dm_write(FRAME_PTR, FRAMES[0]).unwrap();
        let at = frame(&mut sy).unwrap();
        let ring = Ring {
            dest: "org1",
            pair: 1,
            halves: [0, 0],
        };
        let u = unit(&mut sy, at, &ring);
        assert_eq!(u.len(), RING_WORDS as usize);
        // slices 2 and 3 start at words 80 and 120
        assert_eq!(u[..4], [1080, 1120, 1081, 1121]);
        assert_eq!(u[78..], [1119, 1159]);
    }

    #[test]
    fn transmit_descriptors_of_another_layout_are_refused() {
        let mut sy = blank();
        assert!(check_tx(&mut sy).is_err());
        put_tcbs(&mut sy);
        check_tx(&mut sy).unwrap();
        sy.dm_write(TCBS.start + 1, SLICE - 1).unwrap();
        assert!(check_tx(&mut sy).unwrap_err().contains("transmit"));
        assert_eq!(frame(&mut blank()), None);
    }
}
