//! The decode-time resolved transfer: [`MemXfer`] with its address form ([`Addr`]) and what it
//! moves ([`Data`]).
use super::super::decode_cache::ComputeOp;

/// How the access address is formed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::core) enum Addr {
    /// No memory access (register forms).
    None,
    /// Absolute address (Type 14a).
    Direct(u32),
    /// `Ii` post-modified by `Mm` (the register number includes the DAG2 offset).
    PostM(u8),
    /// `Ii + Mm`, no write-back, no wrap.
    PreM(u8),
    /// `Ii` post-modified by a signed immediate.
    PostImm(u32),
    /// `Ii + immediate`, no write-back.
    PreImm(u32),
}

/// What moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::core) enum Data {
    /// Universal register `ureg`, loaded or stored.
    Reg { ureg: u8, write: bool },
    /// An immediate store (Type 16a/b), also written to the next word in SIMD mode.
    Imm(u32),
    /// `MODIFY(Is, Mm)` (Type 7): no memory access; `Id = Is + M` always circular.
    Modify { dst: u8, src: u8 },
    /// `Un = <data>` (Type 17), any universal register.
    LoadImm { ureg: u8, value: u32 },
    /// `Rr <-> Ss` (Type 5, swap form).
    Swap { r: u8, s: u8 },
    /// `Rdst = Rsrc` for any universal registers (Type 5, move form).
    Mov { src: u8, dst: u8 },
    /// `Rn = <shifter op> Rx BY <immediate>` (Type 6n) with the register-form opcode.
    Shift { op: u64, n: u8, x: u8, ry: u32 },
    /// A compute field alone (Type 2) that the register-resident kernels do not model.
    Compute,
}

/// One decode-time resolved transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::core) struct MemXfer {
    /// Index register used (`0..16`); unused for [`Addr::Direct`].
    pub ii: u8,
    pub addr: Addr,
    pub data: Data,
    pub compute: Option<ComputeOp>,
}

impl MemXfer {
    /// Whether this transfer is a store to data memory.
    pub(in crate::core) fn is_store(&self) -> bool {
        matches!(self.data, Data::Reg { write: true, .. } | Data::Imm(_))
    }

    /// Whether executing this transfer may change state the block guard assumes constant.
    pub(in crate::core) fn may_change_guard(&self) -> bool {
        match self.data {
            Data::Reg { ureg, write } => write || ureg >= 0x60,
            Data::Imm(_) => true,
            Data::Modify { .. } | Data::Swap { .. } | Data::Shift { .. } | Data::Compute => false,
            Data::LoadImm { ureg, .. } => ureg >= 0x60,
            Data::Mov { dst, .. } => dst >= 0x60,
        }
    }

    /// The one immediate operand of the transfer (address offset, absolute address, stored or
    /// loaded value), if any. A shared handler takes it as a run-time argument.
    pub(in crate::core) fn imm(&self) -> Option<u32> {
        match (self.addr, self.data) {
            (Addr::Direct(a) | Addr::PreImm(a) | Addr::PostImm(a), _) => Some(a),
            (_, Data::Imm(v) | Data::LoadImm { value: v, .. }) => Some(v),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> MemXfer {
        MemXfer {
            ii: 0,
            addr: Addr::Direct(0x9_1000),
            data: Data::Reg {
                ureg: 0,
                write: true,
            },
            compute: None,
        }
    }

    #[test]
    fn only_register_stores_and_immediate_stores_are_stores() {
        let st = store();
        assert!(st.is_store());
        let load = MemXfer {
            data: Data::Reg {
                ureg: 0,
                write: false,
            },
            ..st
        };
        assert!(!load.is_store());
        assert!(MemXfer {
            data: Data::Imm(1),
            ..st
        }
        .is_store());
    }

    #[test]
    fn the_guard_changes_only_with_a_store_or_a_system_register() {
        let st = store();
        assert!(st.may_change_guard());
        let reg = |ureg, write| MemXfer {
            data: Data::Reg { ureg, write },
            ..st
        };
        assert!(!reg(3, false).may_change_guard());
        assert!(
            reg(0x60, false).may_change_guard(),
            "load into a system register"
        );
        let at = |data| MemXfer { data, ..st };
        assert!(!at(Data::Swap { r: 1, s: 2 }).may_change_guard());
        assert!(!at(Data::Compute).may_change_guard());
        assert!(!at(Data::LoadImm { ureg: 8, value: 1 }).may_change_guard());
        assert!(at(Data::LoadImm {
            ureg: 0x70,
            value: 1
        })
        .may_change_guard());
        assert!(at(Data::Mov { src: 0, dst: 0x61 }).may_change_guard());
        assert!(!at(Data::Mov { src: 0x61, dst: 1 }).may_change_guard());
    }

    #[test]
    fn imm_is_the_address_offset_or_the_value() {
        assert_eq!(store().imm(), Some(0x9_1000));
        let m = |addr, data| MemXfer {
            addr,
            data,
            ..store()
        };
        assert_eq!(m(Addr::PostM(1), Data::Imm(5)).imm(), Some(5));
        assert_eq!(m(Addr::PostM(1), Data::Compute).imm(), None);
    }
}
