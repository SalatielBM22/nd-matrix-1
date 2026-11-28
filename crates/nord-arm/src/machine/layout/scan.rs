//! Masked-word index of a `bank0_CODE.bin` image: the base of the layout discovery.
//!
//! A new OS release is a recompile: functions move, so the 24-bit offset of every `B`/`BL` and
//! every literal-pool address changes, while the instructions around them stay. [`mask`] clears
//! those position dependent parts; a window of masked words is hashed with a polynomial hash
//! that is the same for a window wherever it sits ([`Image::hash_at`], [`Image::find`]), so a
//! function is found again by `(length, hash)` without storing any firmware word (D20, D128).
//!
//! The rule is shared with `tools/fw_addr_map.py` (masks) and `tools/arm_layout.py` (the same
//! hash, so the Python harness finds the same addresses); `tools/tests/test_arm_layout.py` and
//! the tests below pin the hash of one synthetic window to the same value.
//!
//! Provenance: `mask` is EMPIRICAL (the masks of `tools/fw_addr_map.py`, which mapped 27 v1.66
//! addresses to v1.68 uniquely; see `docs/research/arm-layout-discovery.md`). The hash base is
//! the FNV 64 prime, ASSUMED (any odd constant works; collisions would show as "ambiguous").

/// Address the image is loaded at (`boot::LOAD_BASE`).
pub const LOAD_BASE: u32 = 0xC000_0000;
/// Polynomial base, odd so that it has an inverse modulo 2^64.
const BASE: u64 = 0x0000_0100_0000_01B3;
/// Mask value of an address-like word (outside the 32-bit range: no real word equals it).
pub const WILD: u64 = 1 << 32;
/// Word ranges that look like addresses of the image or of the SRAM init block.
const ADDRESS_LIKE: [(u32, u32); 2] = [(0xC000_0000, 0xC060_0000), (0x8000_0000, 0x8010_0000)];

/// `word` with the position dependent parts cleared (ARM `B`/`BL`/`BLX` offset, address words).
pub fn mask(word: u32) -> u64 {
    if (word >> 25) & 7 == 0b101 {
        return u64::from(word & 0xFF00_0000);
    }
    if ADDRESS_LIKE
        .iter()
        .any(|&(lo, hi)| (lo..hi).contains(&word))
    {
        return WILD;
    }
    u64::from(word)
}

/// FNV-1a 64 of `bytes` (the fingerprint `ns4 firmware info` prints).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// Inverse of an odd `b` modulo 2^64 (Newton iteration, 6 steps double the correct bits to 64).
fn inverse(b: u64) -> u64 {
    (0..6).fold(b, |x, _| {
        x.wrapping_mul(2u64.wrapping_sub(b.wrapping_mul(x)))
    })
}

/// The words of one image with a prefix hash, so any window hashes in O(1).
pub struct Image {
    words: Vec<u32>,
    /// `prefix[i] = sum_{j<i} mask(w[j]) * BASE^j` (wrapping).
    prefix: Vec<u64>,
    /// `inv[i] = BASE^-i` (wrapping).
    inv: Vec<u64>,
}

impl Image {
    /// Index `code` (little endian words; a trailing partial word is ignored).
    pub fn new(code: &[u8]) -> Self {
        let words: Vec<u32> = code
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let step = inverse(BASE);
        let (mut pw, mut pi) = (1u64, 1u64);
        let mut prefix = Vec::with_capacity(words.len() + 1);
        let mut inv = Vec::with_capacity(words.len());
        let mut acc = 0u64;
        prefix.push(0);
        for &w in &words {
            acc = acc.wrapping_add(mask(w).wrapping_mul(pw));
            prefix.push(acc);
            inv.push(pi);
            pw = pw.wrapping_mul(BASE);
            pi = pi.wrapping_mul(step);
        }
        Self { words, prefix, inv }
    }

    /// Number of words.
    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Word at position `pos`.
    pub fn word(&self, pos: usize) -> u32 {
        self.words[pos]
    }

    /// Address of word position `pos`.
    pub fn addr(pos: usize) -> u32 {
        LOAD_BASE + 4 * pos as u32
    }

    /// Word position of `addr`, if it is a word aligned address inside the image.
    pub fn pos(&self, addr: u32) -> Option<usize> {
        let off = addr.checked_sub(LOAD_BASE)?;
        let pos = (off / 4) as usize;
        (off % 4 == 0 && pos < self.words.len()).then_some(pos)
    }

    /// Hash of the masked window `[pos, pos + len)`, `None` past the end.
    pub fn hash_at(&self, pos: usize, len: usize) -> Option<u64> {
        let end = pos.checked_add(len)?;
        (end <= self.words.len() && len > 0).then(|| {
            self.prefix[end]
                .wrapping_sub(self.prefix[pos])
                .wrapping_mul(self.inv[pos])
        })
    }

    /// Every position whose masked window of `len` words hashes to `hash`.
    pub fn find(&self, len: usize, hash: u64) -> Vec<usize> {
        if len == 0 || len > self.words.len() {
            return Vec::new();
        }
        (0..=self.words.len() - len)
            .filter(|&p| {
                self.prefix[p + len]
                    .wrapping_sub(self.prefix[p])
                    .wrapping_mul(self.inv[p])
                    == hash
            })
            .collect()
    }

    /// The literal that the instruction at `pos` loads, when it is `ldr rX, [pc, #+imm]`.
    pub fn ldr_literal(&self, pos: usize) -> Option<u32> {
        let w = *self.words.get(pos)?;
        // cond 0101 U=1 B=0 W=0 L=1 Rn=1111 (offset addressing, add, word, pc base)
        if (w >> 16) & 0xFFF != 0x59F {
            return None;
        }
        self.words.get(pos + 2 + (w & 0xFFF) as usize / 4).copied()
    }

    /// Positions of `ldr rX, [pc, #imm]` instructions whose literal equals `value`.
    pub fn literal_loads(&self, value: u32) -> Vec<usize> {
        (0..self.words.len())
            .filter(|&p| self.ldr_literal(p) == Some(value))
            .collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Little endian bytes of `words`.
    pub fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// A filler word stream that is unique per position and never address-like or a branch.
    pub fn filler(n: usize, seed: u32) -> Vec<u32> {
        (0..n as u32)
            .map(|i| 0xE300_0000 | (i.wrapping_mul(2_654_435_761).wrapping_add(seed) & 0x000F_FFFF))
            .collect()
    }

    #[test]
    fn mask_clears_branch_offsets_and_addresses_only() {
        assert_eq!(mask(0xEB12_3456), 0xEB00_0000, "bl offset");
        assert_eq!(mask(0x0A00_0001), 0x0A00_0000, "beq offset");
        assert_eq!(mask(0xC055_B150), WILD, "image address");
        assert_eq!(mask(0x8000_1000), WILD, "sram address");
        assert_eq!(mask(0xE3A0_0001), 0xE3A0_0001, "mov r0,#1");
        assert_eq!(mask(0xC060_0000), 0xC060_0000, "above the image range");
    }

    #[test]
    fn fnv1a64_matches_the_published_vectors() {
        assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xAF63_DC4C_8601_EC8C);
    }

    #[test]
    fn the_inverse_undoes_the_base() {
        assert_eq!(BASE.wrapping_mul(inverse(BASE)), 1);
    }

    #[test]
    fn a_window_hashes_the_same_wherever_it_sits() {
        let win = [
            0xE92D_4010,
            0xEB00_0010,
            0xE59F_0004,
            0xC055_B150,
            0xE8BD_8010,
        ];
        let mut a = filler(64, 1);
        a.splice(10..10, win);
        let mut b = filler(80, 9);
        b.splice(33..33, win);
        let (ia, ib) = (Image::new(&bytes(&a)), Image::new(&bytes(&b)));
        let h = ia.hash_at(10, 5).unwrap();
        assert_eq!(ib.hash_at(33, 5), Some(h));
        assert_eq!(ia.find(5, h), vec![10]);
        assert_eq!(ib.find(5, h), vec![33]);
        // the same window with another branch offset and another pool address still matches
        let mut c = filler(40, 5);
        c.splice(
            7..7,
            [
                0xE92D_4010,
                0xEB7F_FFFF,
                0xE59F_0004,
                0xC02F_0000,
                0xE8BD_8010,
            ],
        );
        assert_eq!(Image::new(&bytes(&c)).find(5, h), vec![7]);
    }

    #[test]
    fn a_changed_instruction_breaks_the_match_and_the_hash_is_pinned() {
        let win = [
            0xE92D_4010,
            0xEB00_0010,
            0xE59F_0004,
            0xC055_B150,
            0xE8BD_8010,
        ];
        let img = Image::new(&bytes(&win));
        // Pinned value, computed independently with plain Python ints (also asserted by `tools/tests/test_arm_layout.py`).
        assert_eq!(img.hash_at(0, 5), Some(0x44EF_7369_DE61_15C4));
        let mut other = win;
        other[0] = 0xE92D_4030;
        assert!(img
            .find(5, Image::new(&bytes(&other)).hash_at(0, 5).unwrap())
            .is_empty());
    }

    #[test]
    fn hash_at_and_find_refuse_out_of_range_windows() {
        let img = Image::new(&bytes(&filler(8, 0)));
        assert_eq!(img.hash_at(6, 4), None);
        assert_eq!(img.hash_at(0, 0), None);
        assert!(img.find(9, 0).is_empty());
        assert!(img.find(0, 0).is_empty());
    }

    #[test]
    fn ldr_literal_follows_the_pc_relative_load() {
        // ldr r0,[pc,#4] at word 0 loads word 3 (pc reads 8 bytes ahead)
        let img = Image::new(&bytes(&[0xE59F_0004, 0, 0, 0xC055_B150, 0xE1A0_0000]));
        assert_eq!(img.ldr_literal(0), Some(0xC055_B150));
        assert_eq!(img.ldr_literal(4), None, "mov is not a literal load");
        assert_eq!(img.literal_loads(0xC055_B150), vec![0]);
        assert!(img.literal_loads(1).is_empty());
    }

    #[test]
    fn positions_and_addresses_convert_both_ways() {
        let img = Image::new(&bytes(&filler(4, 0)));
        assert_eq!(Image::addr(3), 0xC000_000C);
        assert_eq!(img.pos(0xC000_000C), Some(3));
        assert_eq!(img.pos(0xC000_000D), None);
        assert_eq!(img.pos(0xC000_0010), None);
        assert_eq!(img.pos(0xBFFF_FFFC), None);
        assert_eq!(
            (img.len(), img.is_empty(), img.word(0) >> 24),
            (4, false, 0xE3)
        );
    }
}
