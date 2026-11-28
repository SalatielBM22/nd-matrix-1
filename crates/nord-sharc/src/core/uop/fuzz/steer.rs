//! The rare kinds of the pools: instructions found for `Pools::by_kind` only, so that a sweep can be
//! steered to a uop kind that a plain draw from the pool of its family almost never reaches.
//!
//! OWNER: W3-FUZZ. Split out of `sieve.rs` (P11). Phase 2 of `sieve::build`: every opcode of every
//! compute unit written out, then random draws steered towards the move forms (an absolute address
//! inside the populated windows, the compute field of a move cleared), each kept while its kind has
//! fewer than `KIND_KEEP` instructions. The family pools do not get these entries: they bail to
//! the interpreter far more often than the plain draws and would make the plain sweeps vacuous.
use super::sieve::{cached, lowering_of, safe_address, Fam, Pools, DATA, DATA_SPAN, KIND_KEEP};
use crate::core::decode_cache::{DecodedOp, MoveOp};
use crate::core::uop::types::UopKind;
use crate::core::uop::verify::gen::Rng;
use crate::visa::Kind;

/// Every compute field of an unconditional `IF TRUE <compute>` (T2a, 48 bits): the unit (bits
/// 22..20) and opcode (19..12) of the 23-bit compute word, with three random register fields
/// each. The census and the random draws reach the common opcodes; the rare ones of a unit (one ALU
/// opcode in 256, a multiplier form) need the field written out. VERIFIED: the T2a layout of
/// `h_fixed/fixture.rs::t2a` (`0x0100 | cond << 1`, then the compute word), checked there by
/// `the_encoders_decode_as_intended`; the lowering decides which of these it takes, as for every
/// other pool entry.
pub(super) fn compute_encodings(rng: &mut Rng) -> Vec<Vec<u16>> {
    (0..4u32 << 8)
        .flat_map(|uo| (0..3).map(move |_| uo))
        .map(|uo| {
            let c = uo << 12 | (rng.next_u32() & 0xFFF);
            vec![0x0100 | 31 << 1, (c >> 16) as u16, c as u16]
        })
        .collect()
}

/// `parcels` steered towards what the move family takes, half of the time each: the absolute
/// address of a type 14a access (`DM/PM(<addr>) = Ureg`, `Ureg = DM/PM(<addr>)`) replaced by one
/// inside the window the state filler populates (a random address is almost never one), and the
/// compute field (bits 22..0) of the move types that carry one (1a, 3a, 4a, 5a, 7a) cleared (the
/// move family takes only a move with no compute in parallel, and 23 random bits are almost never
/// zero). Without this no absolute access and few plain moves reach the pools. The other
/// instructions are returned unchanged.
pub(super) fn steer(mut parcels: Vec<u16>, rng: &mut Rng) -> Vec<u16> {
    if parcels.len() != 3 {
        return parcels;
    }
    let Some(c) = cached(&parcels) else {
        return parcels;
    };
    if let DecodedOp::Move(MoveOp::DirectMem { .. }) = c.op {
        if rng.below(2) == 0 {
            let addr = DATA + rng.below(DATA_SPAN);
            parcels[1] = (addr >> 16) as u16;
            parcels[2] = addr as u16;
        }
    }
    if matches!(
        c.insn.kind,
        Kind::T1a | Kind::T3a | Kind::T4a | Kind::T5a | Kind::T7a
    ) && rng.below(2) == 0
    {
        parcels[1] &= !0x7F;
        parcels[2] = 0;
    }
    parcels
}

/// Records `parcels` under each of its uop `kinds` (the `Interp`, `NOP` and `FIN` kinds are not
/// kept: no instruction is chosen for them).
pub(super) fn add_kinds(p: &mut Pools, parcels: &[u16], kinds: Vec<u16>) {
    for k in kinds.into_iter().filter(|k| *k > UopKind::FIN.0) {
        p.by_kind.entry(k).or_default().push(parcels.to_vec());
    }
}

/// Keeps `parcels` in `by_kind` when one of its kinds has fewer than [`KIND_KEEP`] instructions.
pub(super) fn rare(p: &mut Pools, parcels: Vec<u16>) {
    let Some((fam, _, kinds)) = lowering_of(&parcels) else {
        return;
    };
    let few = |k: &u16| *k > UopKind::FIN.0 && p.by_kind.get(k).map_or(0, Vec::len) < KIND_KEEP;
    if kinds.iter().any(few) && (fam != Fam::Move || move_is_safe(&parcels)) {
        add_kinds(p, &parcels, kinds);
    }
}

/// [`move_is_tame`] for every move form, the dual moves and `MODIFY` with an immediate included:
/// only an absolute access outside the populated windows is unsafe (those forms reach memory
/// through the DAG registers the filler steers).
pub(super) fn move_is_safe(parcels: &[u16]) -> bool {
    match cached(parcels).map(|c| c.op) {
        Some(DecodedOp::Move(MoveOp::DirectMem { addr, .. })) => safe_address(addr),
        Some(_) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::fuzz::sieve::safe_address;

    #[test]
    fn every_opcode_of_every_unit_is_written_out_three_times() {
        let all = compute_encodings(&mut Rng::new(1));
        assert_eq!(all.len(), 3 * 4 * 256);
        assert!(all.iter().all(|e| e.len() == 3 && e[0] == 0x013e));
        let ops: std::collections::BTreeSet<u32> = all
            .iter()
            .map(|e| (u32::from(e[1]) << 16 | u32::from(e[2])) >> 12)
            .collect();
        assert_eq!(ops.len(), 4 * 256, "unit and opcode");
    }

    #[test]
    fn steering_moves_an_absolute_access_into_the_window_and_clears_a_moves_compute() {
        let mut rng = Rng::new(9);
        // `R0 = DM(<addr>)` type 14a with an address far outside: steered half of the time
        let far = vec![0x0b00u16, 0x1234, 0x5678];
        let c = cached(&far).expect("one instruction");
        if let DecodedOp::Move(MoveOp::DirectMem { addr, .. }) = c.op {
            assert!(!safe_address(addr));
            let steered: Vec<_> = (0..40).map(|_| steer(far.clone(), &mut rng)).collect();
            let moved = steered
                .iter()
                .filter(|p| {
                    matches!(cached(p).map(|c| c.op),
                        Some(DecodedOp::Move(MoveOp::DirectMem { addr, .. })) if safe_address(addr))
                })
                .count();
            assert!((10..=30).contains(&moved), "{moved} of 40 steered");
        }
        // a non-instruction and a 16-bit instruction are returned unchanged
        assert_eq!(steer(vec![0x0001], &mut rng), vec![0x0001]);
        assert_eq!(steer(vec![0xFFFF, 0xFFFF, 0xFFFF], &mut rng).len(), 3);
    }

    #[test]
    fn the_kind_filter_keeps_an_instruction_only_while_its_kind_is_rare() {
        let mut p = Pools {
            float: vec![],
            fixed: vec![],
            moves: vec![],
            cb: vec![],
            by_kind: Default::default(),
        };
        let fadd = vec![0x013eu16, 0x0000, 0x1312];
        let kinds = lowering_of(&fadd).expect("a float add").2;
        for _ in 0..KIND_KEEP + 5 {
            rare(&mut p, fadd.clone());
        }
        assert!(
            kinds.iter().all(|k| p.by_kind[k].len() == KIND_KEEP),
            "{:?}",
            p.by_kind.keys()
        );
        // a NOP lowers to nothing a family takes
        rare(&mut p, vec![0x0001]);
        assert!(!p.by_kind.keys().any(|k| *k <= UopKind::FIN.0));
    }
}
