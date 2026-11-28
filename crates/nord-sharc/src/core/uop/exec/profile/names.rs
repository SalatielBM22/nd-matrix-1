//! Names for the profile: a handler index as text, and the class of an interpreted instruction.
//!
//! OWNER: W2-DRIVE. Text only: nothing here runs on the dispatch path.
use super::super::{h_fixed, h_float, h_flow, h_move};
use crate::core::decode_cache::{CachedInsn, ComputeOp, DecodedOp, FlowOp, MoveOp};
use crate::core::uop::types::{KindFamily, UopKind};

/// The name of handler `k`: the constant when the family names it, else `family+offset`.
pub fn kind_name(k: u16) -> String {
    let known = [
        (UopKind::NOP, "NOP"),
        (UopKind::INTERP, "INTERP"),
        (UopKind::FIN, "FIN"),
        (UopKind::BAIL, "BAIL"),
        (h_float::FGEN, "FGEN"),
        (h_float::FADD, "FADD"),
        (h_float::FSUB, "FSUB"),
        (h_float::FMUL, "FMUL"),
        (h_float::FAVG, "FAVG"),
        (h_float::FCMP, "FCMP"),
        (h_float::FSEL, "FSEL"),
        (h_float::FCONV, "FCONV"),
        (h_float::FABSNEG, "FABSNEG"),
        (UopKind::XMUL, "XMUL"),
        (UopKind::XMULS, "XMULS"),
        (UopKind::XMRT, "XMRT"),
        (UopKind::XSHIFT, "XSHIFT"),
        (UopKind::XSHIFTI, "XSHIFTI"),
        (UopKind::XDUAL, "XDUAL"),
        (UopKind::XMF2, "XMF2"),
        (UopKind::XMF3, "XMF3"),
        (h_move::layout::IMM_STORE, "IMM_STORE"),
        (h_move::layout::MODIFY, "MODIFY"),
        (h_move::layout::MODIFY_IMM, "MODIFY_IMM"),
        (h_move::layout::BITREV_IMM, "BITREV_IMM"),
        (h_move::layout::REG_MOVE, "REG_MOVE"),
        (h_move::layout::REG_SWAP, "REG_SWAP"),
        (h_move::layout::DUAL, "DUAL"),
        (h_move::layout::FUSED_REG_MOVE, "REG_MOVE_C"),
        (h_move::layout::FUSED_REG_SWAP, "REG_SWAP_C"),
        (h_flow::JUMP, "JUMP"),
        (h_flow::JUMP_I, "JUMP_I"),
        (h_flow::RET, "RET"),
        (h_flow::DO_COUNT, "DO_COUNT"),
        (h_flow::DO_UNTIL, "DO_UNTIL"),
        (h_flow::IDLE, "IDLE"),
        (h_flow::SYS_LOAD, "SYS_LOAD"),
    ];
    if let Some((_, n)) = known.iter().find(|(c, _)| c.0 == k) {
        return (*n).to_string();
    }
    let fam = UopKind(k).family();
    let (base, tag) = match fam {
        Some(KindFamily::Fixed) if k < h_fixed::kinds::XMUL_K => (0x200, "XALU"),
        Some(KindFamily::Move) if k < UopKind::MOVE_BASE + 0x20 => (0x300, "XFER"),
        Some(KindFamily::Move) if k < UopKind::MOVE_BASE + 0x24 => (0x320, "LOAD_IMM"),
        Some(KindFamily::Move) if (h_move::layout::FUSED_XFER_BASE..0x360).contains(&k) => {
            (h_move::layout::FUSED_XFER_BASE, "XFER_C")
        }
        Some(KindFamily::Move) if (h_move::layout::COND_XFER_BASE..0x3A0).contains(&k) => {
            (h_move::layout::COND_XFER_BASE, "XFER_IF")
        }
        Some(KindFamily::Core) => (0, "CORE"),
        Some(KindFamily::Float) => (0x100, "FLOAT"),
        Some(KindFamily::Fixed) => (0x200, "FIXED"),
        Some(KindFamily::Move) => (0x300, "MOVE"),
        Some(KindFamily::Flow) => (0x400, "FLOW"),
        None => (0, "?"),
    };
    format!("{tag}+{:#x}", k - base)
}

/// The class of an instruction: its encoding type and what the decoder made of it, e.g.
/// `T1a DualMove/FloatAlu`. Coarse on purpose: the profile groups by it.
pub fn insn_class(c: &CachedInsn) -> String {
    let what = match &c.op {
        DecodedOp::ComputeCond { op, .. } => format!("ComputeCond/{}", compute(op)),
        DecodedOp::ComputeBoth { op } => format!("ComputeBoth/{}", compute(op)),
        DecodedOp::DualMove(d) => format!("DualMove/{}", d.compute.as_ref().map_or("-", compute)),
        DecodedOp::Move(m) => format!("Move/{}", move_op(m)),
        DecodedOp::Flow(f) => format!("Flow/{}", flow(f)),
        other => format!("{other:?}")
            .split([' ', '(', '{'])
            .next()
            .unwrap_or("?")
            .to_string(),
    };
    format!("{:?} {what}", c.insn.kind)
}

fn compute(c: &ComputeOp) -> &'static str {
    match c {
        ComputeOp::Nop => "Nop",
        ComputeOp::FixedAlu { .. } => "FixedAlu",
        ComputeOp::FloatMul { .. } => "FloatMul",
        ComputeOp::FloatAlu { .. } => "FloatAlu",
        ComputeOp::DualAddSub { .. } => "DualAddSub",
        ComputeOp::FixedMult { .. } => "FixedMult",
        ComputeOp::Shifter { .. } => "Shifter",
        ComputeOp::Multifunction { .. } => "Multifunction",
        ComputeOp::Invalid => "Invalid",
    }
}

fn move_op(m: &MoveOp) -> String {
    let (name, comp) = match m {
        MoveOp::LoadImm { .. } => ("LoadImm", None),
        MoveOp::DirectMem { .. } => ("DirectMem", None),
        MoveOp::RegSwap { compute, .. } => ("RegSwap", *compute),
        MoveOp::RegMove { compute, .. } => ("RegMove", *compute),
        MoveOp::DagMem { compute, .. } => ("DagMem", *compute),
        MoveOp::Other => ("Other", None),
    };
    comp.map_or(name.to_string(), |c| {
        format!("{name}+{}", self::compute(&c))
    })
}

fn flow(f: &FlowOp) -> &'static str {
    match f {
        FlowOp::JumpDirect { .. } => "JumpDirect",
        FlowOp::JumpIndirect { .. } => "JumpIndirect",
        FlowOp::Return { .. } => "Return",
        FlowOp::DoUntilCounter { .. } => "DoUntilCounter",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;
    use crate::core::uop::lower::decode::decode_at;

    #[test]
    fn known_kinds_and_ranges_have_readable_names() {
        assert_eq!(kind_name(UopKind::INTERP.0), "INTERP");
        assert_eq!(kind_name(h_float::FADD.0), "FADD");
        assert_eq!(kind_name(h_flow::JUMP.0), "JUMP");
        assert_eq!(kind_name(0x205), "XALU+0x5");
        assert_eq!(kind_name(0x304), "XFER+0x4");
        assert_eq!(kind_name(0x349), "XFER_C+0x9");
        assert_eq!(kind_name(0x360), "REG_MOVE_C");
        assert_eq!(kind_name(0x389), "XFER_IF+0x9");
        assert_eq!(kind_name(0x321), "LOAD_IMM+0x1");
        assert_eq!(kind_name(0x4F0), "FLOW+0xf0");
        assert_eq!(kind_name(0x600), "?+0x600");
    }

    #[test]
    fn an_instruction_class_names_its_type_and_decoded_form() {
        let mut c = core_with(&[0x0001]);
        let pc = c.pc;
        assert_eq!(insn_class(&decode_at(&mut c, pc)), "T21c Nop");
    }
}
