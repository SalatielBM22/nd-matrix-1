//! Register machine and memory of the firmware Leslie processor (`0x1256AD`, PNO core 1).
//!
//! The 1,440 + 445 instructions per call are generated into `fw_leslie_main_*.rs` and
//! `fw_leslie_callee.rs` (`tools/fx_leslie_rust_gen.py`); this file is what they run on. The machine
//! mirrors `tools/fx_pe.py` / `tools/fx_leslie_ops.py`: the routine runs in SIMD mode, so a data
//! register is a pair (`PEx`, `PEy`); a `DM` / `PM` access through `Ii` is the pair of the word
//! at the address and the next word, except a load through `I1` or `I9`, which `BDCST1` /
//! `BDCST9` broadcast; a register holds a 32-bit word or a float of the format `F`
//! ([`super::fw_ext40`]); circular buffers follow `Bi` / `Li`. The memory keeps the firmware's own
//! addresses in a few windows (the words of the boot state, `fw_leslie_data_a`, `_b` and `_c`);
//! a store outside every window is counted in tests, a read there gives 0.
//!
//! No allocation after [`Core::new`].

use super::fw_ext40::Fp;
use super::fw_leslie_data_a as data_a;
use super::fw_leslie_data_b as data_b;
use super::fw_leslie_data_c as data_c;
use super::fw_leslie_pages::PageMap;
use super::fw_leslie_ring::RingAdvance;

/// A register element: a data word or a float.
#[derive(Clone, Copy, Debug)]
pub(super) enum V<F: Fp> {
    W(u32),
    F(F),
}

impl<F: Fp> V<F> {
    #[inline(always)]
    fn fl(self) -> F {
        match self {
            V::W(w) => F::from_word(w),
            V::F(f) => f,
        }
    }

    /// The element read as a 32-bit word (a float keeps its upper 32 bits).
    #[inline(always)]
    pub(super) fn wd(self) -> u32 {
        match self {
            V::W(w) => w,
            V::F(f) => f.to_word(),
        }
    }
}

/// A register: `[PEx, PEy]`.
pub(super) type P<F> = [V<F>; 2];

/// Signal pair address of the call (VERIFIED: the oracle harness `tools/fx_leslie_run.py`).
pub(super) const IO: u32 = 0xB6000;
/// The state pointer `I1` of the processor: the row word `0xB2F2A`.
pub(super) const STATE: u32 = 0xB2F2A;
/// Rotor phase limit word and the three speed words.
pub(super) const LIMIT: u32 = 0xB2F21;
pub(super) const SPEED_WORDS: [u32; 3] = [0xB2F25, 0xB2F26, 0xB2FA1];
/// VERIFIED (ARM capture, `docs/research/organ-preamp-search.md` s10): drive words, all `v / 127`.
pub(super) const DRIVE_WORDS: [u32; 4] = [0xB2F2D, 0xB2F2E, 0xB2F31, 0xB2F32];
pub(super) const MAX_WINDOWS: usize = 24;
/// Marks a word outside every window in the direct address table.
const NO_SLOT: u32 = u32::MAX;
/// The direct address table is built when the windows span at most this many words.
const FAST_SPAN: u32 = 1 << 21;
/// Set in a direct table entry whose window holds the next word address too.
const PAIR_BIT: u32 = 1 << 31;

/// The direct table of word addresses for the windows `win` (see [`Core::fast`]).
fn build_fast(win: &[(u32, u32, u32)]) -> (Box<[u32]>, u32) {
    let live = || win.iter().filter(|w| w.1 > 0);
    let (Some(lo), Some(hi)) = (
        live().map(|w| w.0).min(),
        live().map(|w| w.0.saturating_add(w.1)).max(),
    ) else {
        return (Box::new([]), 0);
    };
    if hi - lo > FAST_SPAN {
        return (Box::new([]), 0);
    }
    let mut t = vec![NO_SLOT; (hi - lo) as usize];
    for &(base, len, off) in win.iter().filter(|w| w.1 > 0) {
        for k in 0..len {
            let e = &mut t[(base - lo + k) as usize];
            if *e == NO_SLOT {
                // bit 31: the winning window holds the next word too (the `left >= 2` of `slot`)
                *e = (off + k) | if k + 1 < len { PAIR_BIT } else { 0 };
            }
        }
    }
    (t.into_boxed_slice(), lo)
}

/// `Ii += Mm` honouring `Li` / `Bi` (`core/dag.rs::dag_next`, VERIFIED by the oracle).
#[inline(always)]
pub(super) fn dag_next(i: u32, m: u32, l: u32, b: u32) -> u32 {
    let nxt = i.wrapping_add(m);
    if l == 0 {
        nxt
    } else if (m as i32) >= 0 {
        if nxt >= b.wrapping_add(l) {
            nxt.wrapping_sub(l)
        } else {
            nxt
        }
    } else if nxt < b {
        nxt.wrapping_add(l)
    } else {
        nxt
    }
}

/// [`dag_next`] as a SHARC+ does it: `B` and `B + L` compared as signed words.
///
/// VERIFIED: the ADSP-21571 simulator, 400 of 400 probe cases (D1110, `dag_probe.py`); the same
/// rule as `nord-sharc` `dag_next_plus`.
#[inline]
pub(super) fn dag_next_signed(i: u32, m: u32, l: u32, b: u32) -> u32 {
    let nxt = i.wrapping_add(m);
    if l == 0 {
        nxt
    } else if (m as i32) >= 0 {
        if nxt as i32 >= b.wrapping_add(l) as i32 {
            nxt.wrapping_sub(l)
        } else {
            nxt
        }
    } else if (nxt as i32) < b as i32 {
        nxt.wrapping_add(l)
    } else {
        nxt
    }
}

/// The processor's registers, DAG registers, flags and memory.
#[derive(Clone, Debug)]
pub(super) struct Core<F: Fp> {
    pub(super) rg: [P<F>; 16],
    pub(super) i: [u32; 16],
    pub(super) m: [u32; 16],
    pub(super) l: [u32; 16],
    pub(super) b: [u32; 16],
    /// Circular bounds compared as signed words ([`dag_next_signed`]), off by default.
    pub(super) signed_bounds: bool,
    pub(super) an: [bool; 2],
    pub(super) az: [bool; 2],
    pub(super) tf: [bool; 2],
    pub(super) win: [(u32, u32, u32); MAX_WINDOWS],
    /// Page table over the span of the windows (built once, see [`PageMap`]).
    pub(super) pages: PageMap,
    pub(super) mem: Box<[u32]>,
    /// Word address to `mem` index over the span of the windows (first window wins, [`NO_SLOT`]
    /// for a word in no window); empty when the span is too wide, then [`Core::slot`] is used.
    fast: Box<[u32]>,
    fast_lo: u32,
    /// Run the hand written chunks (`fw_leslie_native_*.rs`) instead of the generated ones.
    pub(super) native: bool,
    ring: RingAdvance,
    calls: u64,
    #[cfg(test)]
    pcs: Vec<u32>,
    #[cfg(test)]
    stray: u32,
}

impl<F: Fp> Core<F> {
    /// The processor in the state of the boot log, the rotor running at the slow speed words:
    /// limit word `0x7FFFFFFF`, speed words as the ARM re-sends them.
    pub(super) fn new() -> Self {
        let mut win = [(0, 0, 0); MAX_WINDOWS];
        let (mut n, mut total) = (0, 0u32);
        for &(base, words) in data_a::WINDOWS
            .iter()
            .chain(data_b::WINDOWS.iter())
            .chain(data_c::WINDOWS.iter())
        {
            win[n] = (base, words.len() as u32, total);
            total += words.len() as u32;
            n += 1;
        }
        let ff = build_fast(&win[..n]);
        let mut c = Core {
            fast: ff.0,
            fast_lo: ff.1,
            rg: [[V::W(0); 2]; 16],
            i: [0; 16],
            m: [0; 16],
            l: [0; 16],
            b: [0; 16],
            signed_bounds: false,
            an: [false; 2],
            az: [false; 2],
            tf: [false; 2],
            pages: PageMap::new(&win[..n]),
            win,
            mem: vec![0u32; total as usize].into_boxed_slice(),
            native: true,
            ring: RingAdvance::ADVANCE,
            calls: 0,
            #[cfg(test)]
            pcs: Vec::new(),
            #[cfg(test)]
            stray: 0,
        };
        c.boot();
        c
    }

    /// Returns a [`Core::new`] machine to its boot state without allocating (D483).
    pub(super) fn reboot(&mut self) {
        self.mem.fill(0);
        self.rg = [[V::W(0); 2]; 16];
        self.i = [0; 16];
        self.m = [0; 16];
        self.l = [0; 16];
        self.b = [0; 16];
        self.an = [false; 2];
        self.az = [false; 2];
        self.tf = [false; 2];
        self.native = true;
        self.ring = RingAdvance::ADVANCE;
        self.calls = 0;
        #[cfg(test)]
        {
            self.pcs.clear();
            self.stray = 0;
        }
        self.boot();
    }

    /// Writes the boot memory image, registers and speed words into cleared memory.
    fn boot(&mut self) {
        for &(base, words) in data_a::WINDOWS
            .iter()
            .chain(data_b::WINDOWS.iter())
            .chain(data_c::WINDOWS.iter())
        {
            for (k, &w) in words.iter().enumerate() {
                self.wr(base + k as u32, w);
            }
        }
        for n in 0..16 {
            self.rg[n] = [V::W(data_a::ENTRY_R[n]), V::W(data_a::ENTRY_S[n])];
            self.i[n] = data_a::ENTRY_I[n];
            self.m[n] = data_a::ENTRY_M[n];
            self.l[n] = data_a::ENTRY_L[n];
            self.b[n] = data_a::ENTRY_B[n];
        }
        self.wr(LIMIT, 0x7FFF_FFFF);
        self.set_speed_words(data_a::SLOW_SPEED);
    }

    /// A machine with zeroed memory windows `(base, words)` and no boot state: the multi-tap
    /// reverb (`fw_rvbm.rs`) lays out its own instance. Allocates once, here.
    #[cfg(test)]
    pub(super) fn blank(windows: &[(u32, u32)]) -> Self {
        Self::blank_with(windows, PageMap::new)
    }

    /// [`Core::blank`] with the page table from `pages`, for instances that share one table.
    pub(super) fn blank_with(
        windows: &[(u32, u32)],
        pages: impl FnOnce(&[(u32, u32, u32)]) -> PageMap,
    ) -> Self {
        assert!(windows.len() <= MAX_WINDOWS, "too many memory windows");
        let mut win = [(0, 0, 0); MAX_WINDOWS];
        let mut total = 0u32;
        for (k, &(base, len)) in windows.iter().enumerate() {
            win[k] = (base, len, total);
            total += len;
        }
        let ff = build_fast(&win[..windows.len()]);
        Core {
            fast: ff.0,
            fast_lo: ff.1,
            rg: [[V::W(0); 2]; 16],
            i: [0; 16],
            m: [0; 16],
            l: [0; 16],
            b: [0; 16],
            signed_bounds: false,
            an: [false; 2],
            az: [false; 2],
            tf: [false; 2],
            pages: pages(&win[..windows.len()]),
            win,
            mem: vec![0u32; total as usize].into_boxed_slice(),
            native: false,
            ring: RingAdvance::FROZEN,
            calls: 0,
            #[cfg(test)]
            pcs: Vec::new(),
            #[cfg(test)]
            stray: 0,
        }
    }

    /// Zeroes every memory window (no allocation).
    pub(super) fn clear_memory(&mut self) {
        self.mem.fill(0);
    }

    /// Sets the three rotor speed words (`0xB2F25`, `0xB2F26`, `0xB2FA1`).
    pub(super) fn set_speed_words(&mut self, w: [u32; 3]) {
        for (a, v) in SPEED_WORDS.into_iter().zip(w) {
            self.wr(a, v);
        }
    }

    /// Sets the four Leslie drive words (`0xB2F2D / 0xB2F2E / 0xB2F31 / 0xB2F32`).
    ///
    /// VERIFIED: the ARM writes the same `f32` word `v / 127` into all four for
    /// `Edt_OrgCom_kEffectsLeslieDrv` `v = 0..127` (`tools/fx_clients.py --slots`, unit 3,
    /// PNO core 1, `docs/research/organ-preamp-search.md` s10).
    pub(super) fn set_drive_words(&mut self, w: u32) {
        for a in DRIVE_WORDS {
            self.wr(a, w);
        }
    }

    /// Sets how the history ring pointers move between calls (default: the firmware's).
    pub(super) fn set_ring(&mut self, ring: RingAdvance) {
        self.ring = ring;
    }

    /// Calls made so far (the index of the next call).
    pub(super) fn calls(&self) -> u64 {
        self.calls
    }

    /// The history ring behaviour in use.
    pub(super) fn ring(&self) -> RingAdvance {
        self.ring
    }

    /// One call: the signal pair `io = [L0, R0, L1, R1]` is processed in place; returns the pair.
    pub(super) fn call(&mut self, io: [f32; 4]) -> [f32; 4] {
        for (k, v) in io.iter().enumerate() {
            self.wr(IO + k as u32, v.to_bits());
        }
        if self.ring.stride != 0 {
            for (a, v) in self.ring.pointers(self.calls) {
                self.wr(a, v);
            }
        }
        self.calls = self.calls.wrapping_add(1);
        self.i[0] = IO;
        self.i[1] = STATE;
        self.m[0] = 0;
        self.m[1] = 1;
        self.m[2] = 2;
        self.m[9] = 1;
        #[cfg(test)]
        self.pcs.clear();
        self.run_main();
        let mut out = [0.0f32; 4];
        for (k, o) in out.iter_mut().enumerate() {
            *o = f32::from_bits(self.rd(IO + k as u32));
        }
        out
    }

    /// The processor: its generated parts in order.
    fn run_main(&mut self) {
        if self.native {
            self.typed_a();
            self.typed_b();
            self.typed_c();
            self.typed_d();
            self.typed_e();
            return;
        }
        self.main_a();
        self.main_b();
        self.main_c();
        self.main_d();
        self.main_e();
    }

    // --- memory and register access of the generated steps ---------------------------------
    /// Index into `mem` of address `a` and the words left in its window from there on.
    ///
    /// Same result as scanning the windows in order (the first window that holds `a` wins);
    /// the page table only narrows the scan to the windows that overlap the page of `a`.
    #[inline(always)]
    pub(super) fn slot(&self, a: u32) -> Option<(usize, u32)> {
        let cand = self.pages.candidates(a)?;
        for &k in cand {
            if k == PageMap::NONE {
                break;
            }
            let (base, len, off) = self.win[k as usize];
            let d = a.wrapping_sub(base);
            if d < len {
                return Some(((off + d) as usize, len - d));
            }
        }
        None
    }

    /// `mem` index of word address `a` through the direct table (the same word as [`Core::slot`]).
    #[inline(always)]
    fn fidx(&self, a: u32) -> Option<usize> {
        if self.fast.is_empty() {
            return self.slot(a).map(|(s, _)| s);
        }
        match self.fast.get(a.wrapping_sub(self.fast_lo) as usize) {
            Some(&i) if i != NO_SLOT => Some((i & !PAIR_BIT) as usize),
            _ => None,
        }
    }

    /// `mem` index of the pair at `a` when the window that serves `a` holds both words
    /// (the `left >= 2` case of [`Core::ld`] and [`Core::wr2`]; otherwise the lanes resolve apart).
    #[inline(always)]
    fn pidx(&self, a: u32) -> Option<usize> {
        if self.fast.is_empty() {
            return self.slot(a).and_then(|(s, left)| (left >= 2).then_some(s));
        }
        match self.fast.get(a.wrapping_sub(self.fast_lo) as usize) {
            Some(&i) if i != NO_SLOT && i & PAIR_BIT != 0 => Some((i & !PAIR_BIT) as usize),
            _ => None,
        }
    }

    pub(super) fn rd(&self, a: u32) -> u32 {
        self.fidx(a).map_or(0, |s| self.mem[s])
    }

    pub(super) fn wr(&mut self, a: u32, w: u32) {
        if let Some(s) = self.fidx(a) {
            self.mem[s] = w;
        } else {
            #[cfg(test)]
            {
                self.stray += 1;
            }
        }
    }

    /// Store of a pair: `PEx` at `a`, `PEy` at `a + 1`.
    pub(super) fn wr2(&mut self, a: u32, p: P<F>) {
        match self.slot(a) {
            Some((s, left)) if left >= 2 => {
                self.mem[s] = p[0].wd();
                self.mem[s + 1] = p[1].wd();
            }
            _ => {
                self.wr(a, p[0].wd());
                self.wr(a.wrapping_add(1), p[1].wd());
            }
        }
    }

    /// Pair load as words (the typed port): the same words as [`Core::ld`].
    #[inline(always)]
    pub(super) fn ld_w(&self, a: u32) -> [u32; 2] {
        match self.pidx(a) {
            Some(s) => [self.mem[s], self.mem[s + 1]],
            None => [self.rd(a), self.rd(a.wrapping_add(1))],
        }
    }

    /// Store of a pair of words (the typed port): the same stores as [`Core::wr2`].
    #[inline(always)]
    pub(super) fn wr2_w(&mut self, a: u32, p: [u32; 2]) {
        match self.pidx(a) {
            Some(s) => {
                self.mem[s] = p[0];
                self.mem[s + 1] = p[1];
            }
            None => {
                self.wr(a, p[0]);
                self.wr(a.wrapping_add(1), p[1]);
            }
        }
    }

    #[inline(always)]
    pub(super) fn r(&self, n: usize) -> P<F> {
        self.rg[n]
    }

    pub(super) fn ld(&self, a: u32) -> P<F> {
        match self.slot(a) {
            Some((s, left)) if left >= 2 => [V::W(self.mem[s]), V::W(self.mem[s + 1])],
            _ => [V::W(self.rd(a)), V::W(self.rd(a.wrapping_add(1)))],
        }
    }

    /// Load through `I1` or `I9`: the `PEx` word in both elements.
    pub(super) fn ldb(&self, a: u32) -> P<F> {
        [V::W(self.rd(a)); 2]
    }

    #[inline(always)]
    pub(super) fn a(&self, k: usize, off: i32) -> u32 {
        self.i[k].wrapping_add(off as u32)
    }

    /// `Ii` after `Ii += Mm` (circular when `Li != 0`).
    #[inline(always)]
    pub(super) fn modi(&self, i: usize, mm: usize) -> u32 {
        self.stepped(i, self.m[mm])
    }

    /// `Ii` after `Ii += imm`.
    #[inline(always)]
    pub(super) fn modimm(&self, i: usize, imm: u32) -> u32 {
        self.stepped(i, imm)
    }

    #[inline(always)]
    fn stepped(&self, i: usize, delta: u32) -> u32 {
        if self.signed_bounds {
            dag_next_signed(self.i[i], delta, self.l[i], self.b[i])
        } else {
            dag_next(self.i[i], delta, self.l[i], self.b[i])
        }
    }

    /// `Ii + Mm` without wrap or write-back (the register pre-modify form).
    pub(super) fn plain(&self, i: usize, j: usize) -> u32 {
        self.i[i].wrapping_add(self.m[j])
    }

    /// Instruction marker (the pc log exists in tests only).
    #[inline(always)]
    pub(super) fn tick(&mut self, _pc: u32) {
        #[cfg(test)]
        self.pcs.push(_pc);
    }

    #[cfg(test)]
    pub(super) fn ticks(&self) -> usize {
        self.pcs.len()
    }

    #[cfg(test)]
    pub(super) fn stray(&self) -> u32 {
        self.stray
    }

    #[inline(always)]
    pub(super) fn f(v: V<F>) -> F {
        v.fl()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_wraps_by_one_buffer_length() {
        assert_eq!(dag_next(10, 2, 0, 0), 12, "L = 0 is a plain add");
        assert_eq!(dag_next(108, 2, 10, 100), 100, "reaches B + L: subtract L");
        assert_eq!(dag_next(100, u32::MAX, 10, 100), 109, "below B: add L");
    }

    #[test]
    fn windows_map_addresses_and_unmapped_words_read_zero() {
        let mut c = Core::<f32>::new();
        assert_eq!(c.rd(LIMIT), 0x7FFF_FFFF);
        assert_eq!(c.rd(0x1), 0, "outside every window");
        c.wr(IO, 0x1234);
        assert_eq!(c.rd(IO), 0x1234);
        assert_eq!(c.stray(), 0);
        c.wr(0x1, 5);
        assert_eq!(c.stray(), 1);
        c.set_speed_words([1, 2, 3]);
        assert_eq!((c.rd(SPEED_WORDS[0]), c.rd(SPEED_WORDS[2])), (1, 3));
    }

    #[test]
    fn pair_access_at_a_window_edge_splits_like_two_single_accesses() {
        // windows [10, 14) and [14, 18) are adjacent: a pair at 13 straddles them
        let mut c = Core::<f32>::blank(&[(10, 4), (14, 4)]);
        c.wr2(12, [V::W(1), V::W(2)]);
        c.wr2(13, [V::W(3), V::W(4)]);
        assert_eq!(
            [c.rd(12), c.rd(13), c.rd(14)],
            [1, 3, 4],
            "13 / 14 across the two windows"
        );
        let p = c.ld(13);
        assert_eq!((p[0].wd(), p[1].wd()), (3, 4));
        c.wr2(17, [V::W(7), V::W(8)]);
        assert_eq!(
            c.rd(17),
            7,
            "the low word lands in the last word of a window"
        );
        assert_eq!(
            (c.rd(18), c.stray()),
            (0, 1),
            "the high word is outside every window"
        );
        let q = c.ld(17);
        assert_eq!((q[0].wd(), q[1].wd()), (7, 0));
        c.wr2(9, [V::W(5), V::W(6)]);
        assert_eq!(
            (c.rd(10), c.stray()),
            (6, 2),
            "pair entering a window from below"
        );
    }

    #[test]
    fn pair_loads_broadcast_only_through_the_ldb_form() {
        let mut c = Core::<f32>::new();
        c.wr(IO, 7);
        c.wr(IO + 1, 9);
        assert_eq!(c.ld(IO)[1].wd(), 9);
        assert_eq!(c.ldb(IO)[1].wd(), 7);
    }
}
