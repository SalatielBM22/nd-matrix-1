//! Read-only backing store behind a [`super::flash_dev::FlashDevice`]: the words the sparse array
//! does not hold come from here instead of reading as erased (`docs/research/lle-flash-reads.md`).
//!
//! The backing is a pure function of the flash word address: no interior state, so a read needs
//! no lock and no heap allocation beyond what the implementation does for its own I/O. The
//! device's own `array` (programmed words, synthetic images) always wins over the backing.
//! Opt-in only: a device without a backing behaves exactly as before (D22 / D136 digests).

use std::fmt::Debug;

/// A read-only source of 16 bit flash words.
pub trait FlashBacking: Debug + Send + Sync {
    /// The word at flash word address `fa`, or `None` when this source has nothing there (the
    /// device then reads it as erased).
    fn word(&self, fa: u32) -> Option<u32>;
}

/// A backing over a byte slice held in memory: halfword `i` is bytes `2 * i` and `2 * i + 1`,
/// big endian, like the stream the ARM's block layer writes (`ffs_image`). Used by tests and by
/// callers that already hold the bytes.
#[derive(Clone, Debug, Default)]
pub struct SliceBacking {
    bytes: Vec<u8>,
}

impl SliceBacking {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }
}

impl FlashBacking for SliceBacking {
    fn word(&self, fa: u32) -> Option<u32> {
        let at = (fa as usize).checked_mul(2)?;
        let b = self.bytes.get(at..at.checked_add(2)?)?;
        Some((u32::from(b[0]) << 8) | u32::from(b[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slice_serves_big_endian_halfwords_and_nothing_past_its_end() {
        let s = SliceBacking::new(vec![0x12, 0x34, 0xAB, 0xCD, 0xEF]);
        assert_eq!(s.word(0), Some(0x1234));
        assert_eq!(s.word(1), Some(0xABCD));
        assert_eq!(s.word(2), None, "a lone trailing byte is not a word");
        assert_eq!(s.word(u32::MAX), None);
    }

    #[test]
    fn a_word_address_at_the_top_of_the_address_space_does_not_overflow() {
        // `fa * 2 + 2` wraps in `usize` only on a 32 bit target (on 64 bit this cannot fail); the
        // checked add returns `None` instead of panicking (debug) or wrapping (release)
        let s = SliceBacking::new(vec![0; 4]);
        for fa in [u32::MAX, u32::MAX - 1, (usize::MAX / 2) as u32] {
            assert_eq!(s.word(fa), None);
        }
    }

    #[test]
    fn an_empty_slice_serves_nothing() {
        assert_eq!(SliceBacking::default().word(0), None);
    }
}
