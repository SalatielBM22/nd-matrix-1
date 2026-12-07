//! Specialised plain loads and stores of the compiled programs (see `compile::specialise`).
//!
//! The address mode and the register shape of a load or store are known when the program is
//! compiled, so each combination is its own op kind (`LOADK`, `STOREK`) and its handler is a const
//! generic function without a run time decode. The behaviour is that of `fastexec::Machine::apply`
//! (`K::LOAD`, `K::STORE`) and `exec.rs`; the tests below run every combination against the
//! reference executor.

use super::compile::{ctl, LOADK, STOREK};
use super::{Machine, Row};

// The 20 load kinds and the 15 store kinds follow each other, sit above the control ops and end
// below 145, where the arms of `fastexec::run_item` (literals 110 to 144) stop.
const _: () = assert!(LOADK == 110);
const _: () = assert!(LOADK + 20 == STOREK);
const _: () = assert!(STOREK + 15 <= 145);
const _: () = assert!(LOADK > ctl::REF);

impl Machine {
    /// [`Self::ea`] with the address mode `AK` (0 direct, 1 / 2 post modify by `M` / immediate, 3 / 4
    /// pre modify) known at compile time.
    #[inline(always)]
    fn ea_k<const AK: i32>(&mut self, row: &Row) -> u32 {
        if AK == 0 {
            return row[3] as u32;
        }
        let ia = row[3] as usize & 15;
        let step = if AK == 1 || AK == 3 {
            self.m[row[4] as usize & 15] as i32
        } else {
            row[4]
        };
        let sum = i64::from(self.i[ia]) + i64::from(step);
        let moved = if self.l[ia] == 0 {
            sum as u32
        } else {
            self.wrap(ia, sum)
        };
        if AK <= 2 {
            std::mem::replace(&mut self.i[ia], moved)
        } else {
            moved
        }
    }

    /// A plain load. `SH` 0: pair of `d` registers (next word), 1: pair, same word, 2: one 32 bit
    /// register, 3: long word pair (see `compile::load_shape`).
    #[inline(always)]
    pub(super) fn load_k<const AK: i32, const SH: i32>(&mut self, row: &Row) {
        let a = self.ea_k::<AK>(row);
        let reg = row[1] as usize;
        match SH {
            0 | 1 => {
                let lo = self.rd(a);
                let hi = self.rd(if SH == 0 { a.wrapping_add(1) } else { a });
                self.d[reg & 31] = u64::from(lo) << 8;
                self.d[(reg & 31) ^ 16] = u64::from(hi) << 8;
            }
            2 => {
                let lo = self.rd(a);
                self.put32(reg, lo);
            }
            _ => {
                let n = reg & !1;
                let (lo, hi) = (self.rd(a & !1), self.rd(a | 1));
                self.put32(n, lo);
                self.put32(n | 1, hi);
            }
        }
    }

    /// A plain store. `SH` 0: `d` register and its twin, 1: one 32 bit register twice, 2: long word
    /// pair.
    #[inline(always)]
    pub(super) fn store_k<const AK: i32, const SH: i32>(&mut self, row: &Row) {
        let a = self.ea_k::<AK>(row);
        let reg = row[1] as usize;
        match SH {
            0 => {
                let (lo, hi) = (
                    (self.d[reg & 31] >> 8) as u32,
                    (self.d[(reg & 31) ^ 16] >> 8) as u32,
                );
                self.wr(a, lo);
                self.wr(a.wrapping_add(1), hi);
            }
            1 => {
                let v = self.get32(reg);
                self.wr(a, v);
                self.wr(a.wrapping_add(1), v);
            }
            _ => {
                let n = reg & !1;
                let (lo, hi) = (self.get32(n), self.get32(n | 1));
                self.wr(a & !1, lo);
                self.wr(a | 1, hi);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::compile::{compile, LOADK, STOREK};
    use super::super::tables::kind as K;
    use super::*;

    /// xorshift32 (deterministic test data).
    fn next(s: &mut u32) -> u32 {
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        *s
    }

    /// Machine with random data registers and a random DM window around `0xB3000`; `circular`
    /// makes `I2` a 16 word circular buffer that the post and pre modifies wrap around.
    fn machine(circular: bool) -> Machine {
        let mut m = Machine::new();
        let mut s = 0x1234_5678u32;
        for w in m.mem[0x1_E000..0x1_E400].iter_mut() {
            *w = next(&mut s);
        }
        for r in m.d.iter_mut() {
            *r = (u64::from(next(&mut s)) << 8) | u64::from(next(&mut s) & 0xFF);
        }
        m.m[4] = 3;
        m.i[2] = 0xB_3000 + 20;
        if circular {
            (m.b[2], m.l[2], m.i[2]) = (0xB_3000, 16, 0xB_300E);
        }
        m
    }

    /// The reference result of the single item `row` and the compiled one: the whole machine state
    /// must be equal. Returns the compiled op kind.
    fn agree(row: Row, circular: bool) -> i32 {
        let rows = vec![[K::INS, 1, 0, 0, 0, 0, 0, 0], row];
        let (mut a, mut b) = (machine(circular), machine(circular));
        a.run(&rows);
        let prog = compile(&rows);
        b.call_compiled(&prog, (b.i[0], b.i[1]));
        assert_eq!(a.d, b.d, "d {row:?}");
        assert_eq!((a.i, a.m, a.l, a.b), (b.i, b.m, b.l, b.b), "index {row:?}");
        assert!(a.mem == b.mem, "DM {row:?}");
        prog.ops[0][0]
    }

    /// `[kind, reg, address mode, I register or direct address, M register or step, flags]`.
    fn item(kind: i32, reg: i32, mode: i32, flags: i32) -> Row {
        let (p, q) = match mode {
            0 => (0xB_3010, 0),
            1 | 3 => (2, 4),
            _ => (2, 5),
        };
        [kind, reg, mode, p, q, flags, 0, 0]
    }

    #[test]
    fn every_specialised_load_equals_the_reference_executor() {
        // shapes: pair of d registers (0), the same word twice (1), one 32 bit register (2), long
        // word (3)
        let shapes = [(3, 0, 0), (3, 2, 1), (32 + 5, 0, 2), (32 + 12, 1, 3)];
        for circular in [false, true] {
            for mode in 0..=4 {
                for (reg, flags, shape) in shapes {
                    let kind = agree(item(K::LOAD, reg, mode, flags), circular);
                    assert_eq!(kind, LOADK + 4 * mode + shape, "mode {mode} shape {shape}");
                }
            }
        }
    }

    #[test]
    fn every_specialised_store_equals_the_reference_executor() {
        // shapes: d register and its twin (0), one 32 bit register twice (1), long word (2)
        let shapes = [(3, 0, 0), (32 + 5, 0, 1), (32 + 12, 1, 2)];
        for circular in [false, true] {
            for mode in 0..=4 {
                for (reg, flags, shape) in shapes {
                    let kind = agree(item(K::STORE, reg, mode, flags), circular);
                    assert_eq!(kind, STOREK + 3 * mode + shape, "mode {mode} shape {shape}");
                }
            }
        }
    }

    #[test]
    fn run_of_float_words_stops_at_the_window_like_single_writes() {
        let words = [1.0f32, 2.0, 3.0, 4.0];
        let mut a = Machine::new();
        let mut b = Machine::new();
        // inside, straddling the end of the window, and entirely outside
        for base in [0xB_3000u32, 0x9_5000 + 0x3_0000 - 2, 0x1000] {
            a.wr_f_run(base, &words);
            for (k, &v) in words.iter().enumerate() {
                b.wr_f(base + k as u32, v);
            }
        }
        assert!(a.mem == b.mem);
        assert_eq!(a.rd_f(0xB_3003), 4.0);
        assert_eq!(a.rd_f(0x9_5000 + 0x3_0000 - 1), 2.0);
    }
}
