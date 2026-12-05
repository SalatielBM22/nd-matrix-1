//! Decode of an instruction into its [`MemXfer`]: the memory forms from the instruction word,
//! the register forms from the decoded op.
use super::super::decode_cache::{ComputeOp, DecodedOp, MoveOp};
use super::super::shifter::{shift_imm_params, shift_imm_plus_differs};
use super::super::sign_extend;
use super::{Addr, Data, MemXfer};
use crate::visa::{bits, lw_flag, Insn, Kind};

impl MemXfer {
    /// The transfer of the instruction `insn` (instruction word `w`), when it is a form this
    /// module lowers: unconditional, not long-word.
    pub(in crate::core) fn from_insn(insn: &Insn, w: u64) -> Option<MemXfer> {
        let kind = insn.kind;
        if lw_flag(kind, w) {
            return None;
        }
        let cond = bits(w, 37, 33);
        let bit = |b| bits(w, b, b) == 1;
        let compute = || ComputeOp::decode(bits(w, 22, 0));
        let bank = |b: u32| if bit(b) { 8u8 } else { 0 };
        // the index register `Ii` (bits 43..41) in the bank selected by `bank_bit`
        let index = |bank_bit: u32| bits(w, 43, 41) as u8 + bank(bank_bit);
        // a universal register `bits(hi, lo)` loaded or (write bit `wr`) stored
        let reg = |hi: u32, lo: u32, wr: u32| Data::Reg {
            ureg: bits(w, hi, lo) as u8,
            write: bit(wr),
        };
        Some(match kind {
            Kind::T14a => MemXfer {
                ii: 0,
                addr: Addr::Direct(bits(w, 31, 0) as u32),
                data: reg(38, 32, 40),
                compute: None,
            },
            Kind::T15a => MemXfer {
                ii: index(44),
                addr: Addr::PreImm(bits(w, 31, 0) as u32),
                data: reg(38, 32, 40),
                compute: None,
            },
            Kind::T15b => MemXfer {
                ii: index(37),
                addr: Addr::PreImm(sign_extend(bits(w, 22, 16) as u32, 7)),
                data: reg(29, 23, 40),
                compute: None,
            },
            Kind::T3a | Kind::T3b if cond == 31 => {
                let b = bank(32);
                let (ii, mi) = (bits(w, 43, 41) as u8 + b, bits(w, 40, 38) as u8 + b);
                MemXfer {
                    ii,
                    addr: if bit(44) {
                        Addr::PostM(mi)
                    } else {
                        Addr::PreM(mi)
                    },
                    data: reg(29, 23, 31),
                    compute: (kind == Kind::T3a).then(compute),
                }
            }
            Kind::T3c => MemXfer {
                ii: bits(w, 43, 41) as u8,
                addr: Addr::PostM(bits(w, 40, 38) as u8),
                data: reg(35, 32, 37),
                compute: None,
            },
            Kind::T4a | Kind::T4b if cond == 31 => {
                let data = sign_extend(bits(w, 32, 27) as u32, 6);
                MemXfer {
                    ii: index(40),
                    addr: if bit(38) {
                        Addr::PostImm(data)
                    } else {
                        Addr::PreImm(data)
                    },
                    data: reg(26, 23, 39),
                    compute: (kind == Kind::T4a).then(compute),
                }
            }
            Kind::T16a | Kind::T16b => {
                let b = bank(37);
                let value = if kind == Kind::T16a {
                    bits(w, 31, 0) as u32
                } else {
                    sign_extend(bits(w, 31, 16) as u32, 16)
                };
                MemXfer {
                    ii: index(37),
                    addr: Addr::PostM(bits(w, 40, 38) as u8 + b),
                    data: Data::Imm(value),
                    compute: None,
                }
            }
            Kind::T7a | Kind::T7b if cond == 31 => {
                let b = bank(38);
                let src = bits(w, 32, 30) as u8 + b;
                MemXfer {
                    ii: src,
                    addr: Addr::PostM(bits(w, 29, 27) as u8 + b),
                    data: Data::Modify {
                        dst: src ^ bits(w, 26, 24) as u8,
                        src,
                    },
                    compute: (kind == Kind::T7a).then(compute),
                }
            }
            _ => return None,
        })
    }

    /// The register-form transfer of an unconditional decoded op, when lowered.
    pub(in crate::core) fn from_decoded(op: &DecodedOp, w: u64) -> Option<MemXfer> {
        let none = |data, compute| MemXfer {
            ii: 0,
            addr: Addr::None,
            data,
            compute,
        };
        match *op {
            DecodedOp::Move(MoveOp::LoadImm { ureg, value }) => {
                Some(none(Data::LoadImm { ureg, value }, None))
            }
            DecodedOp::Move(MoveOp::RegSwap {
                r,
                s,
                cond: 31,
                compute,
            }) => Some(none(Data::Swap { r, s }, compute)),
            DecodedOp::Move(MoveOp::RegMove {
                src,
                dst,
                cond: 31,
                compute,
            }) => Some(none(Data::Mov { src, dst }, compute)),
            DecodedOp::ShiftImm if bits(w, 37, 33) == 31 && !shift_imm_plus_differs(w) => {
                shift_imm_params(w).map(|(op, n, x, ry)| {
                    none(
                        Data::Shift {
                            op,
                            n: n as u8,
                            x: x as u8,
                            ry,
                        },
                        None,
                    )
                })
            }
            DecodedOp::ComputeCond { cond: 31, op } | DecodedOp::ComputeBoth { op }
                if op != ComputeOp::Invalid =>
            {
                Some(none(Data::Compute, Some(op)))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::support::core_at_zero;
    use super::*;

    #[test]
    fn long_word_and_conditional_forms_are_not_lowered() {
        let c = core_at_zero(&[0x1180, 0x0009, 0x2196]); // DM(0x92196) = R0 (LW)
        let d = c.fetch(0);
        assert!(MemXfer::from_insn(&d.insn, d.w).is_none());
        let c = core_at_zero(&[0x6c7e, 0x10bf]);
        let d = c.fetch(0);
        let m = MemXfer::from_insn(&d.insn, d.w).unwrap();
        assert!(m.to_rust().starts_with("MemXfer { ii: "), "{}", m.to_rust());
        assert!(!m.may_change_guard() || matches!(m.data, Data::Reg { write: true, .. }));
    }

    /// The decoded form of the instruction at 0 of `parcels`.
    fn xfer(parcels: &[u16]) -> Option<MemXfer> {
        let c = core_at_zero(parcels);
        let d = c.fetch(0);
        MemXfer::from_insn(&d.insn, d.w)
            .or_else(|| MemXfer::from_decoded(&DecodedOp::from_insn(0, &d.insn, d.w), d.w))
    }

    #[test]
    fn the_forms_decode_to_their_address_and_data_shapes() {
        let m = xfer(&[0x1100, 0x0009, 0x2196]).unwrap(); // T14a store
        assert_eq!(
            (m.addr, m.data),
            (
                Addr::Direct(0x9_2196),
                Data::Reg {
                    ureg: 0,
                    write: true
                }
            )
        );
        let m = xfer(&[0x6c7e, 0x10bf]).unwrap(); // T4b post-modify immediate
        assert!(matches!(m.addr, Addr::PostImm(_)), "{m:?}");
        let m = xfer(&[0x6c3e, 0x10bf]).unwrap(); // T4b pre-modify immediate
        assert!(matches!(m.addr, Addr::PreImm(_)), "{m:?}");
        let m = xfer(&[0x043e, 0x583f]).unwrap(); // T7b MODIFY
        assert!(matches!(m.data, Data::Modify { .. }), "{m:?}");
        let m = xfer(&[0x9040, 0x0000, 0x0000]).unwrap(); // T16a immediate store
        assert!(
            matches!((m.addr, m.data), (Addr::PostM(_), Data::Imm(0))),
            "{m:?}"
        );
        let m = xfer(&[0x0f0e, 0x3eb0, 0xf34d]).unwrap(); // T17 R14 = 0x3eb0f34d
        assert_eq!(
            (m.addr, m.data),
            (
                Addr::None,
                Data::LoadImm {
                    ureg: 14,
                    value: 0x3eb0_f34d
                }
            )
        );
        assert!(xfer(&[0x0001]).is_none(), "a NOP has no transfer");
    }
}
