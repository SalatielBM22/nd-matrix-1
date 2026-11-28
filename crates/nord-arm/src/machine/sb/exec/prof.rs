//! OWNER: W2-XCORE (profile counters). Dynamic dispatch counts of the tier-2 executor by uop kind.
//!
//! With the cargo feature `sb-prof`, `exec::run_sb` calls [`count`] once per uop it dispatches
//! (the top-level loop only: a `PRED` body that is skipped is not counted, a fused uop is one
//! dispatch). The counters are thread-local plain integers, so they cost nothing to the other
//! threads and a profile run is deterministic. Without the feature [`count`] is an empty inline
//! function and [`take`] returns zeros: the production executor carries no counter.
//!
//! Consumers: `arm-sb-prof` (`crates/nord-tools`), which turns the table into dispatches per
//! guest instruction, the fused-pair rate and the kind mix.

use crate::machine::sb::uop::k;

/// True when this build counts dispatches (feature `sb-prof`).
pub const ENABLED: bool = cfg!(feature = "sb-prof");

#[cfg(feature = "sb-prof")]
thread_local! {
    static KINDS: [std::cell::Cell<u64>; 256] = const { [const { std::cell::Cell::new(0) }; 256] };
    static PREV: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static PAIRS: std::cell::RefCell<std::collections::HashMap<(u8, u8), u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static WORDS: std::cell::RefCell<std::collections::HashMap<u32, u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Count one execution of the guest word `word` that a `GENERIC` or `GENERIC_END` uop handed to the
/// interpreter (no-op without the feature): the profile of what neither a lowerer nor a fast arm
/// (`exec_flow/fast.rs`) takes.
#[inline(always)]
pub fn count_word(word: u32) {
    #[cfg(feature = "sb-prof")]
    WORDS.with(|w| *w.borrow_mut().entry(word).or_insert(0) += 1);
    #[cfg(not(feature = "sb-prof"))]
    let _ = word;
}

/// Take and reset the counts of adjacent dispatch pairs `(previous kind, kind)` of this thread,
/// most frequent first (empty without the feature): the candidates of a superinstruction. A pair
/// across a taken guard or a trace entry is counted too, so treat the top rows as an upper bound.
pub fn take_pairs() -> Vec<((u8, u8), u64)> {
    #[allow(unused_mut)]
    let mut v: Vec<((u8, u8), u64)> = Vec::new();
    #[cfg(feature = "sb-prof")]
    PAIRS.with(|p| v.extend(p.borrow_mut().drain()));
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Take and reset the `GENERIC*` word counts of this thread, most executed first (empty without
/// the feature).
pub fn take_words() -> Vec<(u32, u64)> {
    #[allow(unused_mut)]
    let mut v: Vec<(u32, u64)> = Vec::new();
    #[cfg(feature = "sb-prof")]
    WORDS.with(|w| v.extend(w.borrow_mut().drain()));
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Count one dispatch of uop kind `kind` (no-op without the feature).
#[inline(always)]
pub fn count(kind: u8) {
    #[cfg(feature = "sb-prof")]
    KINDS.with(|c| {
        let cell = &c[kind as usize];
        cell.set(cell.get() + 1);
        let prev = PREV.replace(kind);
        PAIRS.with(|p| *p.borrow_mut().entry((prev, kind)).or_insert(0) += 1);
    });
    #[cfg(not(feature = "sb-prof"))]
    let _ = kind;
}

/// Take and reset the counters of this thread (all zero without the feature).
pub fn take() -> Box<[u64; 256]> {
    #[allow(unused_mut)]
    let mut out = Box::new([0u64; 256]);
    #[cfg(feature = "sb-prof")]
    KINDS.with(|c| {
        for (o, cell) in out.iter_mut().zip(c.iter()) {
            *o = cell.replace(0);
        }
    });
    out
}

/// Mnemonic of a uop kind for reports (`dp<form>.<opcode><s>` for the generic data-processing ids).
pub fn kind_name(kind: u8) -> String {
    const SPECIAL: [&str; 12] = [
        "MOV_IMM", "MOV_REG", "MVN_IMM", "ADD_IMM", "SUB_IMM", "ADD_REG", "SUB_REG", "CMP_IMM",
        "CMP_REG", "TST_IMM", "TST_REG", "ORR_IMM",
    ];
    const MEM: [&str; 17] = [
        "LDR_IMM", "LDRB_IMM", "STR_IMM", "STRB_IMM", "LDR_REG", "LDRB_REG", "STR_REG", "STRB_REG",
        "LDRH", "LDRSH", "LDRSB", "STRH", "LDRD", "STRD", "LDM", "STM", "LDR_ABS",
    ];
    const FLOW: [&str; 11] = [
        "PRED",
        "GUARD",
        "GUARD_REG_EQ",
        "LOOP_BACK",
        "EXIT",
        "EXIT_REG",
        "EXIT_REG_ARM",
        "GENERIC",
        "GENERIC_END",
        "MRS",
        "MSR_C",
    ];
    const FUSED: [&str; 5] = [
        "CMP_GUARD_I",
        "CMP_GUARD_R",
        "TST_GUARD_I",
        "MOV_PAIR",
        "LDR_PAIR",
    ];
    const DP: [&str; 16] = [
        "and", "eor", "sub", "rsb", "add", "adc", "sbc", "rsc", "tst", "teq", "cmp", "cmn", "orr",
        "mov", "bic", "mvn",
    ];
    match kind {
        0..=95 => format!(
            "{}{}.f{}",
            DP[(kind >> 1 & 15) as usize],
            if kind & 1 != 0 { "s" } else { "" },
            kind >> 5
        ),
        96..=107 => SPECIAL[(kind - 96) as usize].to_string(),
        k::MUL => "MUL".to_string(),
        k::MULS => "MULS".to_string(),
        k::MLA => "MLA".to_string(),
        k::MLAS => "MLAS".to_string(),
        112..=128 => MEM[(kind - 112) as usize].to_string(),
        144..=154 => FLOW[(kind - 144) as usize].to_string(),
        160..=164 => FUSED[(kind - 160) as usize].to_string(),
        other => format!("kind{other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_defined_kind_has_a_distinct_name_and_an_unknown_one_a_numbered_name() {
        let mut names: Vec<String> = (0..=255u8)
            .filter(|id| k::family(*id) != k::Family::Invalid)
            .map(kind_name)
            .collect();
        assert_eq!(names.len(), k::DEFINED);
        assert!(names.iter().all(|n| !n.starts_with("kind")));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), k::DEFINED, "names are distinct");
        assert_eq!(kind_name(200), "kind200");
        assert_eq!(kind_name(k::dp(1, 4, true)), "adds.f1");
        assert_eq!(kind_name(k::LDM), "LDM");
    }

    #[test]
    fn generic_words_are_counted_most_executed_first_and_reset() {
        take_words();
        count_word(0xE1A0_0000);
        count_word(0xE12F_FF1E);
        count_word(0xE12F_FF1E);
        let w = take_words();
        if ENABLED {
            assert_eq!(w, vec![(0xE12F_FF1E, 2), (0xE1A0_0000, 1)]);
        } else {
            assert!(w.is_empty());
        }
        assert!(take_words().is_empty());
    }

    #[test]
    fn adjacent_pairs_are_counted_most_frequent_first() {
        take();
        take_pairs();
        for kind in [k::MOV_IMM, k::ADD_IMM, k::MOV_IMM, k::ADD_IMM] {
            count(kind);
        }
        let p = take_pairs();
        if ENABLED {
            assert_eq!(p[0], ((k::MOV_IMM, k::ADD_IMM), 2));
        } else {
            assert!(p.is_empty());
        }
    }

    #[test]
    fn counting_follows_the_feature_and_take_resets() {
        take();
        count(k::MOV_IMM);
        count(k::MOV_IMM);
        count(k::LDM);
        let t = take();
        if ENABLED {
            assert_eq!((t[k::MOV_IMM as usize], t[k::LDM as usize]), (2, 1));
        } else {
            assert!(t.iter().all(|c| *c == 0));
        }
        assert!(take().iter().all(|c| *c == 0), "take resets the counters");
    }
}
