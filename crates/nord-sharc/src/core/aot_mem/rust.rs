//! A [`MemXfer`] as a Rust expression of the generated AOT module.
use super::{Addr, Data, MemXfer};
use std::fmt::Write as _;

impl MemXfer {
    /// Rust expression of this constant for the generated module (`MemXfer`, `Addr`, `Data`,
    /// `ComputeOp` in scope).
    #[cfg(test)]
    pub(in crate::core) fn to_rust(self) -> String {
        self.to_rust_with(None)
    }

    /// [`MemXfer::to_rust`] with the immediate of [`MemXfer::imm`] written as the expression
    /// `imm` (a handler argument) instead of its value.
    pub(in crate::core) fn to_rust_with(self, imm: Option<&str>) -> String {
        let mut s = String::new();
        let num = |v: u32| imm.map_or_else(|| format!("0x{v:x}"), str::to_string);
        let addr = match self.addr {
            Addr::None => "Addr::None".to_string(),
            Addr::Direct(a) => format!("Addr::Direct({})", num(a)),
            Addr::PostM(m) => format!("Addr::PostM({m})"),
            Addr::PreM(m) => format!("Addr::PreM({m})"),
            Addr::PostImm(d) => format!("Addr::PostImm({})", num(d)),
            Addr::PreImm(d) => format!("Addr::PreImm({})", num(d)),
        };
        let data = match self.data {
            Data::Reg { ureg, write } => format!("Data::Reg {{ ureg: {ureg}, write: {write} }}"),
            Data::Imm(v) => format!("Data::Imm({})", num(v)),
            Data::Modify { dst, src } => format!("Data::Modify {{ dst: {dst}, src: {src} }}"),
            Data::LoadImm { ureg, value } => {
                format!("Data::LoadImm {{ ureg: {ureg}, value: {} }}", num(value))
            }
            Data::Swap { r, s } => format!("Data::Swap {{ r: {r}, s: {s} }}"),
            Data::Mov { src, dst } => format!("Data::Mov {{ src: {src}, dst: {dst} }}"),
            Data::Shift { op, n, x, ry } => {
                format!("Data::Shift {{ op: 0x{op:x}, n: {n}, x: {x}, ry: 0x{ry:x} }}")
            }
            Data::Compute => "Data::Compute".to_string(),
        };
        let compute = match self.compute {
            Some(c) => format!("Some(ComputeOp::{c:?})"),
            None => "None".to_string(),
        };
        let _ = write!(
            s,
            "MemXfer {{ ii: {}, addr: {addr}, data: {data}, compute: {compute} }}",
            self.ii
        );
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_immediate_is_a_handler_argument_in_the_shared_form() {
        let m = MemXfer {
            ii: 3,
            addr: Addr::PreImm(0xffff_ffe4),
            data: Data::Reg {
                ureg: 0,
                write: false,
            },
            compute: None,
        };
        assert_eq!(m.imm(), Some(0xffff_ffe4));
        assert!(m.to_rust().contains("Addr::PreImm(0xffffffe4)"));
        assert!(m.to_rust_with(Some("imm")).contains("Addr::PreImm(imm)"));
        let l = MemXfer {
            addr: Addr::None,
            data: Data::LoadImm { ureg: 8, value: 7 },
            ..m
        };
        assert_eq!(l.imm(), Some(7));
        assert!(l.to_rust_with(Some("imm")).contains("value: imm"));
        let s = MemXfer {
            addr: Addr::PostM(2),
            data: Data::Swap { r: 1, s: 2 },
            ..m
        };
        assert_eq!(s.imm(), None);
        assert_eq!(s.to_rust_with(None), s.to_rust());
    }

    #[test]
    fn every_data_form_prints_its_own_constructor() {
        let at = |data| MemXfer {
            ii: 1,
            addr: Addr::PostM(2),
            data,
            compute: None,
        };
        for (data, text) in [
            (Data::Imm(0x10), "Data::Imm(0x10)"),
            (
                Data::Modify { dst: 3, src: 2 },
                "Data::Modify { dst: 3, src: 2 }",
            ),
            (Data::Mov { src: 1, dst: 9 }, "Data::Mov { src: 1, dst: 9 }"),
            (
                Data::Shift {
                    op: 0xc8,
                    n: 1,
                    x: 2,
                    ry: 31,
                },
                "Data::Shift { op: 0xc8, n: 1, x: 2, ry: 0x1f }",
            ),
            (Data::Compute, "Data::Compute"),
        ] {
            let s = at(data).to_rust();
            assert!(s.contains(text), "{s}");
            assert!(
                s.starts_with("MemXfer { ii: 1, addr: Addr::PostM(2), data: "),
                "{s}"
            );
            assert!(s.ends_with("compute: None }"), "{s}");
        }
    }
}
