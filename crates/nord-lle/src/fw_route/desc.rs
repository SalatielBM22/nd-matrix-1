//! SPORT DMA descriptors of a DSP image, read from its L2 image (`coreN_l2.bin`,
//! `tools/ns4_dsp_ldr.py --sram`). Port of `tools/oq36_pno_fx_transfer.py`; no descriptor value is
//! embedded here, they are read from the user's own image at run time (D20, D128).

/// VERIFIED (`docs/research/oq36-pno-fx-transfer.md`): the L2 image starts at byte `0x2000_0000`.
pub const L2_BASE: u32 = 0x2000_0000;
/// EMPIRICAL (same note): the descriptor tables of the FX, PNO and ORG images lie in
/// `0x2000_4000..0x2001_0000`.
const TABLE: std::ops::Range<u32> = 0x2000_4000..0x2001_0000;
/// VERIFIED (`docs/research/lle-fx-stage-install.md`): byte address of `DM(0)` of core 1; core 2
/// is [`CORE_SPAN`] above.
const CORE1: u32 = 0x2800_0000;
pub const CORE_SPAN: u32 = 0x0080_0000;

/// VERIFIED (`BITP_DMA_CFG_*`, `nord-sharc/src/core/periph/dma.rs`): memory write (receive).
const WNR: u32 = 1 << 1;
/// VERIFIED (same): two-dimensional work unit.
const TWOD: u32 = 1 << 26;

/// One descriptor: `[next, ADDRSTART, CFG, XCNT, XMOD (, YCNT, YMOD)]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desc {
    pub at: u32,
    pub next: u32,
    pub addr: u32,
    pub cfg: u32,
    pub xcnt: u32,
    pub xmod: i32,
    pub ycnt: u32,
    pub ymod: i32,
}

impl Desc {
    /// Writes memory (the chip receives).
    pub fn is_receive(&self) -> bool {
        self.cfg & WNR != 0
    }

    pub fn is_2d(&self) -> bool {
        self.cfg & TWOD != 0
    }

    /// `(core 0 or 1, DM word)` of every word of the unit, in wire order.
    pub fn words(&self) -> Vec<(usize, u32)> {
        let mut out = Vec::new();
        let mut a = self.addr;
        for _ in 0..self.ycnt {
            for x in 0..self.xcnt {
                if let Some(w) = core_dm(a) {
                    out.push(w);
                }
                // the last element of a row steps by YMOD instead of XMOD
                let step = if x + 1 == self.xcnt && self.is_2d() {
                    self.ymod
                } else {
                    self.xmod
                };
                a = a.wrapping_add(step as u32);
            }
        }
        out
    }
}

/// `(core 0 or 1, DM word)` of a byte address in the two cores' data memory.
pub fn core_dm(byte: u32) -> Option<(usize, u32)> {
    let off = byte.checked_sub(CORE1)?;
    (off < 2 * CORE_SPAN).then_some(((off / CORE_SPAN) as usize, (off % CORE_SPAN) / 4))
}

/// Every descriptor of the L2 image whose next pointer and data address are plausible.
pub fn parse(l2: &[u8]) -> Vec<Desc> {
    let word = |i: usize| {
        l2.get(4 * i..4 * i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut out = Vec::new();
    let mut i = (TABLE.start - L2_BASE) as usize / 4;
    let end = (l2.len() / 4).min((TABLE.end - L2_BASE) as usize / 4);
    while i < end {
        let w: Vec<u32> = (i..i + 7).filter_map(word).collect();
        let ok = w.len() == 7
            && TABLE.contains(&w[0])
            && core_dm(w[1]).is_some()
            && (1..=256).contains(&w[3]);
        if !ok {
            i += 1;
            continue;
        }
        let two = w[2] & TWOD != 0;
        if two && !(1..=256).contains(&w[5]) {
            i += 1;
            continue;
        }
        out.push(Desc {
            at: L2_BASE + 4 * i as u32,
            next: w[0],
            addr: w[1],
            cfg: w[2],
            xcnt: w[3],
            xmod: w[4] as i32,
            ycnt: if two { w[5] } else { 1 },
            ymod: if two { w[6] as i32 } else { 0 },
        });
        i += if two { 7 } else { 5 };
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An L2 image with `descs` (raw words) placed one after another at the table start.
    pub(crate) fn l2_with(descs: &[&[u32]]) -> Vec<u8> {
        let mut v = vec![0u8; 0x4000];
        for d in descs {
            for w in d.iter() {
                v.extend(w.to_le_bytes());
            }
        }
        v.extend([0u8; 64]);
        v
    }

    /// 2D transmit of two interleaved 4-word columns, `nxt` its ring successor.
    pub(crate) fn tx(nxt: u32, addr: u32) -> [u32; 7] {
        [nxt, addr, TWOD | 1, 2, 16, 4, (-12i32) as u32]
    }

    /// 2D receive that splits even words to core 1 and odd words to core 2.
    pub(crate) fn rx(nxt: u32, addr: u32) -> [u32; 7] {
        [
            nxt,
            addr,
            TWOD | WNR | 1,
            2,
            CORE_SPAN,
            4,
            (4 - CORE_SPAN as i32) as u32,
        ]
    }

    #[test]
    fn a_2d_transmit_interleaves_its_columns_and_a_2d_receive_splits_the_cores() {
        let l2 = l2_with(&[&tx(0x2000_4000, 0x2880_0000), &rx(0x2000_401C, 0x2800_0100)]);
        let d = parse(&l2);
        assert_eq!(d.len(), 2);
        assert!(!d[0].is_receive() && d[1].is_receive() && d[0].is_2d());
        assert_eq!(d[0].words(), [0, 4, 1, 5, 2, 6, 3, 7].map(|w| (1usize, w)),);
        assert_eq!(
            d[1].words(),
            [
                (0, 0x40),
                (1, 0x40),
                (0, 0x41),
                (1, 0x41),
                (0, 0x42),
                (1, 0x42),
                (0, 0x43),
                (1, 0x43)
            ]
        );
    }

    #[test]
    fn a_1d_descriptor_is_five_words_and_junk_is_skipped() {
        let l2 = l2_with(&[&[0x2000_4014, 0x2830_0000, 0x0004_4223, 10, 4], &[1, 2, 3]]);
        let d = parse(&l2);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].ycnt, d[0].words().len()), (1, 10));
        assert!(parse(&[]).is_empty());
    }
}
