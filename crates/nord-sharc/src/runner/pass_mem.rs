//! Data-memory snapshot and diff of a pass ([`super::pass::run_pass`]). Both run on every pass
//! over 720K words, so without a peripheral model they read the backing arrays directly instead
//! of calling `dm_read` per word.
use super::pass::{IOP_WORDS, SRAM_WORDS};
use crate::core::Core;

/// Words compared at once; a block without a change is skipped.
const BLOCK: usize = 256;

/// The little-endian words of a byte slice whose length is a multiple of four.
fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| u32::from_le_bytes(b))
}

/// Every watched address, in snapshot order: SRAM, then the IOP window.
fn addresses() -> impl Iterator<Item = u32> {
    SRAM_WORDS.chain(IOP_WORDS)
}

/// Copy of all SRAM and IOP data words.
pub fn snapshot(core: &mut Core) -> Vec<u32> {
    if let Some((sram, iop)) = core.flat_words() {
        let mut out = Vec::with_capacity(sram.len() / 4 + iop.len());
        out.extend(words(sram));
        out.extend_from_slice(iop);
        return out;
    }
    addresses().map(|a| core.dm_read(a).unwrap_or(0)).collect()
}

/// `(address, old, new)` of every word that differs between `before` and the current memory.
pub fn diff(core: &mut Core, before: &[u32]) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::new();
    if let Some((sram, iop)) = core.flat_words() {
        let (old_sram, old_iop) = before.split_at(sram.len() / 4);
        for (k, (new, old)) in sram
            .chunks(4 * BLOCK)
            .zip(old_sram.chunks(BLOCK))
            .enumerate()
        {
            if words(new).zip(old).fold(0, |d, (n, &o)| d | (n ^ o)) != 0 {
                let base = SRAM_WORDS.start + (k * BLOCK) as u32;
                for (a, (n, &o)) in (base..).zip(words(new).zip(old)) {
                    if n != o {
                        out.push((a, o, n));
                    }
                }
            }
        }
        for (k, (new, old)) in iop.chunks(BLOCK).zip(old_iop.chunks(BLOCK)).enumerate() {
            if new != old {
                let base = IOP_WORDS.start + (k * BLOCK) as u32;
                for (a, (&n, &o)) in (base..).zip(new.iter().zip(old)) {
                    if n != o {
                        out.push((a, o, n));
                    }
                }
            }
        }
        return out;
    }
    for (a, &old) in addresses().zip(before) {
        let new = core.dm_read(a).unwrap_or(0);
        if new != old {
            out.push((a, old, new));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// First and last word of both ranges, both sides of a block edge, and a middle word.
    fn probes() -> [u32; 8] {
        let b = BLOCK as u32;
        [
            SRAM_WORDS.start,
            SRAM_WORDS.start + b - 1,
            SRAM_WORDS.start + b,
            0xB_00E2,
            SRAM_WORDS.end - 1,
            IOP_WORDS.start,
            IOP_WORDS.start + b,
            IOP_WORDS.end - 1,
        ]
    }

    /// The reference both paths must equal: one `dm_read` per watched word.
    fn read_all(core: &mut Core) -> Vec<u32> {
        addresses().map(|a| core.dm_read(a).unwrap_or(0)).collect()
    }

    #[test]
    fn the_bulk_snapshot_and_diff_equal_a_dm_read_of_every_word() {
        let mut c = Core::new(&[]);
        assert!(c.flat_words().is_some(), "the bulk path is under test");
        for (k, a) in probes().into_iter().enumerate() {
            c.dm_write(a, 0x1000_0000 + k as u32).unwrap();
        }
        let before = snapshot(&mut c);
        assert_eq!(before, read_all(&mut c));
        for (k, a) in probes().into_iter().enumerate() {
            c.dm_write(a, 0x2000_0000 + k as u32).unwrap();
        }
        let want: Vec<_> = (0..)
            .zip(probes())
            .map(|(k, a)| (a, 0x1000_0000 + k, 0x2000_0000 + k))
            .collect();
        assert_eq!(diff(&mut c, &before), want);
    }

    #[test]
    fn watched_loads_keep_the_word_by_word_path() {
        let mut c = Core::new(&[]);
        c.dm_write(0xB_00E2, 7).unwrap();
        (c.rwatch, c.rwatch_len, c.rwatch_on) = (0xB_00E2, 1, true);
        c.watch_limit = 16;
        assert!(c.flat_words().is_none());
        let before = snapshot(&mut c);
        assert_eq!(c.rwatch_hits.len(), 1, "the load was seen");
        assert!(diff(&mut c, &before).is_empty());
    }
}
