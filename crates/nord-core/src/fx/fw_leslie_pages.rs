//! Page table over the memory windows of the Leslie register machine (`fw_leslie_core.rs`).
//!
//! The machine keeps the firmware's own addresses in a few windows; every load and store looks
//! its address up. Scanning the windows in order costs up to 15 compares per access, so the
//! table maps each 64 word page of the span to the windows that overlap it. The result is the
//! same as the scan (the first window in order that holds the address), which the tests check
//! on every address around the windows.
//!
//! No allocation after [`PageMap::new`].

use super::fw_leslie_core::MAX_WINDOWS;
use std::sync::Arc;

/// Page table of the memory windows: for every 64 word page of the span `[lo, hi)` the indices of
/// the windows that overlap it, in window order (so the first hit equals the in order scan of
/// all windows). A page that more than [`PageMap::WAYS`] windows overlap makes the map fall back
/// to the full list of windows for every address (never the case for the Leslie or the reverb).
#[derive(Clone, Debug)]
pub(super) struct PageMap {
    pub(super) lo: u32,
    pub(super) hi: u32,
    /// Shared, not copied, by clones: the reverb's two page tables are the same for every
    /// instance (D480). About 6 MB, plus about 17 MB for `whole`.
    table: Arc<[[u8; PageMap::WAYS]]>,
    /// Per page `(mem index - address, window end)` when the first window of the page holds all of
    /// it, so the lookup needs no scan; `end == 0` for every other page. Shared like `table`.
    whole: Arc<[(u32, u32)]>,
    all: [u8; MAX_WINDOWS],
    pub(super) exact: bool,
}

impl PageMap {
    const SHIFT: u32 = 6;
    const WAYS: usize = 3;
    pub(super) const NONE: u8 = u8::MAX;

    /// Builds the table of `win` entries `(base, len, offset)`.
    pub(super) fn new(win: &[(u32, u32, u32)]) -> Self {
        let mut all = [Self::NONE; MAX_WINDOWS];
        for (k, a) in all.iter_mut().enumerate().take(win.len()) {
            *a = k as u8;
        }
        let lo = win.iter().map(|w| w.0).min().unwrap_or(0) >> Self::SHIFT;
        let hi = win
            .iter()
            .map(|w| (w.0 + w.1 + (1 << Self::SHIFT) - 1) >> Self::SHIFT)
            .max()
            .unwrap_or(0);
        let mut table = vec![[Self::NONE; Self::WAYS]; (hi.max(lo) - lo) as usize];
        let mut exact = true;
        for (k, &(base, len, _)) in win.iter().enumerate() {
            if len == 0 {
                continue;
            }
            for page in (base >> Self::SHIFT)..=((base + len - 1) >> Self::SHIFT) {
                let slot = &mut table[(page - lo) as usize];
                match slot.iter().position(|&x| x == Self::NONE) {
                    Some(n) => slot[n] = k as u8,
                    None => exact = false,
                }
            }
        }
        let mut whole = vec![(0, 0); table.len()];
        for (page, (w, cand)) in (lo..).zip(whole.iter_mut().zip(&table)) {
            let Some(&(base, len, off)) = win.get(usize::from(cand[0])) else {
                continue;
            };
            let first = page << Self::SHIFT;
            if exact && base <= first && base + len >= first + (1 << Self::SHIFT) {
                *w = (off.wrapping_sub(base), base + len);
            }
        }
        PageMap {
            whole: whole.into(),
            lo: lo << Self::SHIFT,
            hi: hi << Self::SHIFT,
            table: table.into(),
            all,
            exact,
        }
    }

    /// `(mem index, words left in the window)` of `a` without a scan, when the page of `a` lies
    /// wholly inside its first window; `None` means "scan the candidates", not "unmapped".
    #[inline(always)]
    pub(super) fn whole_page(&self, a: u32) -> Option<(usize, u32)> {
        let &(delta, end) = self
            .whole
            .get((a.wrapping_sub(self.lo) >> Self::SHIFT) as usize)?;
        (a < end).then(|| (a.wrapping_add(delta) as usize, end - a))
    }

    /// The window indices to try for address `a` (`NONE` ends the list); `None`: no window can
    /// hold `a`.
    #[inline(always)]
    pub(super) fn candidates(&self, a: u32) -> Option<&[u8]> {
        if !self.exact {
            return Some(&self.all);
        }
        if a < self.lo || a >= self.hi {
            return None;
        }
        Some(&self.table[((a - self.lo) >> Self::SHIFT) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::super::fw_leslie_core::Core;
    use std::sync::Arc;

    /// The window scan that the page table replaces: the first window that holds `a`.
    fn scan(c: &Core<f32>, a: u32) -> Option<(usize, u32)> {
        for &(base, len, off) in &c.win {
            let d = a.wrapping_sub(base);
            if d < len {
                return Some(((off + d) as usize, len - d));
            }
        }
        None
    }

    #[test]
    fn the_page_table_gives_the_same_slot_as_the_window_scan() {
        // the Leslie windows, adjacent windows, overlapping windows (the first one wins) and
        // more overlaps on one page than the table holds (falls back to the full list)
        let cores = [
            Core::<f32>::new(),
            Core::<f32>::blank(&[(10, 4), (14, 4), (100, 70), (200, 1)]),
            Core::<f32>::blank(&[(10, 8), (12, 8), (0, 0), (64, 64)]),
            Core::<f32>::blank(&[(1000, 3), (1003, 3), (1006, 3), (1009, 3), (1012, 3)]),
        ];
        for (n, c) in cores.iter().enumerate() {
            let (lo, hi) = (c.pages.lo.saturating_sub(70), c.pages.hi + 70);
            let probes = (0..300u32)
                .chain(lo..hi)
                .chain([u32::MAX, u32::MAX - 1, 0x7FFF_FFFF]);
            for a in probes {
                assert_eq!(c.slot(a), scan(c, a), "core {n}, address {a:#x}");
            }
        }
        assert!(!cores[3].pages.exact, "five windows on one page: full list");
        assert!(cores[0].pages.exact && cores[1].pages.exact);
    }

    #[test]
    fn a_cloned_map_shares_both_tables() {
        let c = Core::<f32>::blank(&[(100, 200)]);
        let copy = c.pages.clone();
        assert!(Arc::ptr_eq(&c.pages.table, &copy.table));
        assert!(Arc::ptr_eq(&c.pages.whole, &copy.whole));
    }

    #[test]
    fn whole_pages_answer_without_a_scan_and_partial_pages_fall_back() {
        // one window covering words 100..=299: pages 128..192 and 192..256 lie wholly inside
        let c = Core::<f32>::blank(&[(100, 200)]);
        assert_eq!(c.pages.whole_page(128), Some((28, 172)));
        assert_eq!(c.pages.whole_page(255), Some((155, 45)));
        for a in [0, 99, 100, 127, 256, 299, 300, u32::MAX] {
            assert_eq!(c.pages.whole_page(a), None, "address {a}");
        }
        // a second window inside a page that the first covers wholly never wins there
        let o = Core::<f32>::blank(&[(0, 128), (64, 8)]);
        assert_eq!(o.pages.whole_page(66), Some((66, 62)));
        // and a page whose first window covers only part of it is left to the scan
        let p = Core::<f32>::blank(&[(64, 8), (0, 128)]);
        assert_eq!(p.pages.whole_page(66), None);
        assert_eq!(p.slot(66), Some((2, 6)));
    }
}
