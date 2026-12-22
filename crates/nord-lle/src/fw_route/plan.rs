//! Which tone chip buffer lands in which FX words, derived from the descriptors of the images.

use super::desc::{Desc, CORE_SPAN};

/// The tone chips that transmit a 2D block, with the image directory and core that hold the
/// buffer, in receive-block order (the index is the block).
///
/// VERIFIED: PNO core 2, ORG core 1 and ORG core 2 are the three 2D transmitters of the PNO and ORG
/// images, matching the three 2D receive blocks of the FX image. ASSUMED: which transmitter is
/// wired to which block (the board is not in the images). EMPIRICAL for PNO core 2 = block 2: its
/// organ words 24..27 then land on strip `+0x68`, the one dry input FX core 1 passes
/// (`docs/research/lle-core-alias.md`); ORG core 1 = 0 and ORG core 2 = 1 is a plain order.
pub const SOURCES: [(&str, &str, usize); 3] =
    [("org1", "ORG", 0), ("org2", "ORG", 1), ("pno2", "PNO", 1)];

/// One transmit buffer half: the source DM words in wire order.
pub type Half = Vec<u32>;

/// One receive half: `(FX core 0 or 1, DM word)` in wire order, and the DM word the block starts at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RxHalf {
    pub base: u32,
    pub words: Vec<(usize, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Node name of the transmitter.
    pub source: &'static str,
    /// Receive block 0..3.
    pub block: usize,
    /// The two ring halves of the transmit buffer.
    pub tx: [Half; 2],
    /// The two ring halves of the receive block.
    pub rx: [RxHalf; 2],
}

/// VERIFIED (`tests/fw_route_descriptors.rs` on the v1.66 images): every strip unit is X = 2,
/// Y = 40 (80 words), and the receive blocks start 0x28 words apart.
pub const SHAPE: (u32, u32) = (2, 40);
pub const BLOCK_WORDS: u32 = 0x28;

/// 2D transmit rings each tone image holds per core (same test): PNO core 2 only, ORG both cores.
const TRANSMITTERS: [(&str, [usize; 2]); 2] = [("PNO", [0, 1]), ("ORG", [1, 1])];

/// Ring pairs of the 2D descriptors with the wanted direction, in table order.
fn rings(descs: &[Desc], receive: bool) -> Vec<[Desc; 2]> {
    let mut out: Vec<[Desc; 2]> = Vec::new();
    for d in descs {
        if !d.is_2d() || d.is_receive() != receive || out.iter().any(|r| r[1].at == d.at) {
            continue;
        }
        if let Some(n) = descs.iter().find(|n| n.at == d.next && n.next == d.at) {
            out.push([*d, *n]);
        }
    }
    out
}

/// The DM words of a transmit half on core `core`; `None` when the unit leaves that core.
fn tx_half(d: &Desc, core: usize) -> Option<Half> {
    d.words()
        .into_iter()
        .map(|(c, w)| (c == core).then_some(w))
        .collect()
}

/// The links of the three tone chips into the FX receive blocks. `tone` gives the descriptors of
/// an image directory (`PNO`, `ORG`), `fx` those of the FX image. A missing transmitter or a
/// receive side that is not three split blocks is an error: no silent fallback to another wiring.
pub fn links(tone: &dyn Fn(&str) -> Vec<Desc>, fx: &[Desc]) -> Result<Vec<Link>, String> {
    let rx = rings(fx, true);
    if rx.len() != 3 || rx.iter().any(|r| r[0].xmod != CORE_SPAN as i32) {
        return Err(format!(
            "FX image: expected 3 split 2D receive rings, found {}",
            rx.len()
        ));
    }
    if let Some(d) = rx.iter().flatten().find(|d| (d.xcnt, d.ycnt) != SHAPE) {
        return Err(format!(
            "FX image: a receive unit of {} x {} does not fit the {SHAPE:?} strip blocks",
            d.xcnt, d.ycnt
        ));
    }
    for (dir, want) in TRANSMITTERS {
        let found = rings(&tone(dir), false);
        for (core, want) in want.into_iter().enumerate() {
            let on_core = found
                .iter()
                .filter(|r| r.iter().all(|d| tx_half(d, core).is_some()))
                .count();
            if on_core != want {
                return Err(format!(
                    "{dir} image: expected {want} 2D transmit rings on core {}, found {on_core}",
                    core + 1
                ));
            }
        }
        if let Some(d) = found.iter().flatten().find(|d| (d.xcnt, d.ycnt) != SHAPE) {
            return Err(format!(
                "{dir} image: a transmit unit of {} x {} does not fit the {SHAPE:?} strip blocks",
                d.xcnt, d.ycnt
            ));
        }
    }
    let half = |d: &Desc| RxHalf {
        base: d.words().first().map_or(0, |w| w.1),
        words: d.words(),
    };
    for h in 0..2 {
        let base: Vec<u32> = rx.iter().map(|r| half(&r[h]).base).collect();
        if base
            .iter()
            .zip(0..)
            .any(|(&b, k)| b != base[0] + k * BLOCK_WORDS)
        {
            return Err(format!(
                "FX image: receive blocks at {base:#x?} are not {BLOCK_WORDS:#x} words apart"
            ));
        }
    }
    let mut out = Vec::new();
    for (block, (source, dir, core)) in SOURCES.iter().enumerate() {
        let ring = rings(&tone(dir), false)
            .into_iter()
            .find_map(|r| Some([tx_half(&r[0], *core)?, tx_half(&r[1], *core)?]))
            .ok_or_else(|| format!("{dir} image: no 2D transmit ring on core {}", core + 1))?;
        let rx = [half(&rx[block][0]), half(&rx[block][1])];
        // each half must move word for word, half to each FX core: `zip` would hide a short side
        for (t, r) in ring.iter().flat_map(|t| rx.iter().map(move |r| (t, r))) {
            let first = r.words.iter().filter(|w| w.0 == 0).count();
            if t.len() != r.words.len() || 2 * first != r.words.len() {
                return Err(format!(
                    "{source}: transmit half of {} words does not fit receive block {block} \
                     ({} words, {first} on FX core 1)",
                    t.len(),
                    r.words.len()
                ));
            }
        }
        out.push(Link {
            source,
            block,
            tx: ring,
            rx,
        });
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::desc::{
        parse,
        tests::{l2_with, rx, tx},
    };
    use super::*;

    /// Descriptor of the k-th table entry (7 words each).
    fn at(k: u32) -> u32 {
        0x2000_4000 + 28 * k
    }

    /// A strip unit: the 2 x 4 helpers of `desc` widened to 2 x 40.
    fn strip(mut d: [u32; 7]) -> [u32; 7] {
        d[5] = SHAPE.1;
        // a transmitter's columns are 40 words apart
        if d[2] & 2 == 0 {
            d[4] = 4 * BLOCK_WORDS;
            d[6] = (4 - 4 * BLOCK_WORDS as i32) as u32;
        }
        d
    }

    fn table(d: &[[u32; 7]]) -> Vec<u8> {
        l2_with(&d.iter().map(|x| &x[..]).collect::<Vec<_>>())
    }

    /// FX image: three receive rings at DM 0x40, 0x68, 0x90 (pong halves at +0x200).
    pub(crate) fn fx_l2() -> Vec<u8> {
        let base = |b: u32, h: u32| 0x2800_0000 + 4 * (0x40 + BLOCK_WORDS * b + 0x200 * h);
        let d: Vec<[u32; 7]> = (0..6)
            .map(|k| strip(rx(at(k ^ 1), base(k / 2, k % 2))))
            .collect();
        table(&d)
    }

    /// A tone image with one transmit ring per core in `cores`, buffers at DM 0x100 and 0x200.
    pub(crate) fn tone_l2(cores: &[u32]) -> Vec<u8> {
        let mut d = Vec::new();
        for (i, c) in cores.iter().enumerate() {
            let k = 2 * i as u32;
            let base = 0x2800_0000 + c * CORE_SPAN;
            d.push(strip(tx(at(k + 1), base + 0x400)));
            d.push(strip(tx(at(k), base + 0x800)));
        }
        table(&d)
    }

    fn tone(dir: &str) -> Vec<Desc> {
        parse(&match dir {
            "ORG" => tone_l2(&[0, 1]),
            _ => tone_l2(&[1]),
        })
    }

    #[test]
    fn three_transmitters_map_to_three_blocks_split_across_the_fx_cores() {
        let l = links(&tone, &parse(&fx_l2())).unwrap();
        assert_eq!(
            l.iter().map(|x| (x.source, x.block)).collect::<Vec<_>>(),
            [("org1", 0), ("org2", 1), ("pno2", 2)]
        );
        assert_eq!(l[2].tx[0][..4], [0x100, 0x128, 0x101, 0x129]);
        assert_eq!((l[2].rx[0].base, l[2].rx[1].base), (0x90, 0x290));
        assert_eq!(l[2].rx[0].words[..2], [(0, 0x90), (1, 0x90)]);
    }

    #[test]
    fn a_block_of_another_shape_or_place_is_refused() {
        let short = |dir: &str| {
            let mut d = tone(dir);
            d.iter_mut().for_each(|x| x.ycnt -= 1);
            d
        };
        let fx = parse(&fx_l2());
        assert!(links(&short, &fx).unwrap_err().contains("transmit unit"));
        let mut uneven = fx.clone();
        uneven.iter_mut().for_each(|x| x.ycnt -= 1);
        assert!(links(&tone, &uneven).unwrap_err().contains("receive unit"));
        let mut moved = fx.clone();
        moved[4].addr += 4;
        assert!(links(&tone, &moved).unwrap_err().contains("words apart"));
    }

    #[test]
    fn a_transmitter_too_many_or_too_few_is_refused() {
        let both = |_: &str| parse(&tone_l2(&[0, 1]));
        let err = links(&both, &parse(&fx_l2())).unwrap_err();
        assert!(err.contains("PNO image: expected 0"), "{err}");
    }

    #[test]
    fn a_missing_ring_is_an_error_not_another_wiring() {
        let none = |_: &str| Vec::new();
        assert!(links(&none, &parse(&fx_l2())).unwrap_err().contains("PNO"));
        assert!(links(&tone, &[]).unwrap_err().contains("FX image"));
    }
}
