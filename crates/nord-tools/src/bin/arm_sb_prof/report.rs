//! The text report of `arm-sb-prof`: counters only, never a time, so two runs print identical text.

use nord_arm::machine::sb::exec::prof::kind_name;
use nord_arm::machine::sb::{ExitKind, SbState};

/// Bin edges of the trace-length histograms (inclusive upper bounds).
const BINS: [usize; 8] = [4, 8, 16, 24, 32, 48, 64, 128];

fn bin(len: usize) -> usize {
    BINS.iter()
        .position(|b| len <= *b)
        .unwrap_or(BINS.len() - 1)
}

fn pct(a: u64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        100.0 * a as f64 / b as f64
    }
}

/// Histograms over the live traces: `(by count, by entries)` of uops per trace and of the
/// `n_guest` of the trace.
pub fn histograms(sb: &SbState) -> ([[u64; 8]; 2], [[u64; 8]; 2]) {
    let (mut uops, mut guest) = ([[0u64; 8]; 2], [[0u64; 8]; 2]);
    for (_, t) in sb.cache.iter_live() {
        let w = u64::from(t.enters);
        uops[0][bin(t.uops.len())] += 1;
        uops[1][bin(t.uops.len())] += w;
        guest[0][bin(usize::from(t.n_guest))] += 1;
        guest[1][bin(usize::from(t.n_guest))] += w;
    }
    (uops, guest)
}

fn hist_line(name: &str, h: &[[u64; 8]; 2]) -> String {
    let cells: Vec<String> = BINS
        .iter()
        .enumerate()
        .map(|(i, b)| format!("<={b}:{}/{}", h[0][i], h[1][i]))
        .collect();
    format!("hist {name} (traces/entries) {}", cells.join(" "))
}

/// Coarse class of an ARM word for the `GENERIC*` table (what a lowerer would have to take on).
pub fn class_of(w: u32) -> String {
    let cond = if w >> 28 == 14 { "" } else { " cc" };
    let (l, rd15) = (w >> 20 & 1 != 0, w >> 12 & 15 == 15);
    let base = match w >> 25 & 7 {
        0 if w & 0x0FFF_FFF0 == 0x012F_FF10 => "bx".to_string(),
        0 if w & 0x0FFF_FFF0 == 0x012F_FF30 => "blx reg".to_string(),
        0 if w & 0x0FC0_00F0 == 0x0000_0090 => "mul/mla".to_string(),
        0 if w & 0x0F80_00F0 == 0x0080_0090 => "long mul".to_string(),
        0 if w & 0x0FB0_00F0 == 0x0100_0090 => "swp".to_string(),
        0 if w & 0x90 == 0x90 => format!("half/dbl {}", if l { "ld" } else { "st" }),
        0 if w & 0x0190_0000 == 0x0100_0000 => "mrs/msr/clz/dsp".to_string(),
        0 | 1 => format!("dp{}", if rd15 { " pc" } else { "" }),
        2 | 3 => format!(
            "{}{}{}",
            if l { "ldr" } else { "str" },
            if w >> 22 & 1 != 0 { "b" } else { "" },
            if rd15 { " pc" } else { "" }
        ),
        4 => format!(
            "{}{}",
            if l { "ldm" } else { "stm" },
            if w >> 15 & 1 != 0 { " pc" } else { "" }
        ),
        5 => format!("b{}", if w >> 24 & 1 != 0 { "l" } else { "" }),
        6 => "coproc ldst".to_string(),
        _ if w >> 24 & 1 != 0 => "swi".to_string(),
        _ => "cdp/mcr/mrc".to_string(),
    };
    format!("{base}{cond}")
}

/// The report of one window: `kinds` is the dispatch table (zeros without the `sb-prof` feature),
/// `words` the executed `GENERIC*` words, most executed first (only their classes are printed:
/// the words are firmware bytes, D20).
pub fn render(
    sb: &SbState,
    kinds: &[u64; 256],
    words: &[(u32, u64)],
    pairs: &[((u8, u8), u64)],
    insns: u64,
) -> String {
    let s = &sb.stats;
    let dispatched: u64 = kinds.iter().sum();
    let mut out = String::new();
    let mut line = |t: String| {
        out.push_str(&t);
        out.push('\n');
    };
    let interpreted: u64 = words.iter().map(|w| w.1).sum();
    line(format!(
        "window insns {insns}: in traces {} ({:.2}%), tier-1 slices {}, GENERIC words run by the interpreter {interpreted} (needs sb-prof)",
        s.guest_in_traces,
        pct(s.guest_in_traces, insns),
        s.guest_in_tier1,
    ));
    line(format!(
        "traces: enters {} insns/enter {:.2} built {} failed {} dropped {} flushes {} live {} uops {}",
        s.enters,
        s.insns_per_enter(),
        s.built,
        s.build_failed,
        s.dropped,
        s.flushes,
        sb.cache.live_count(),
        sb.cache.uops_total()
    ));
    let exits: Vec<String> = [
        ExitKind::Direct,
        ExitKind::Indirect,
        ExitKind::IndirectArm,
        ExitKind::Dynamic,
        ExitKind::Stale,
        ExitKind::LoopBack,
        ExitKind::Watch,
    ]
    .iter()
    .map(|k| format!("{k:?}={}", s.exits[*k as usize]))
    .collect();
    line(format!("exits {}", exits.join(" ")));
    let (uops, guest) = histograms(sb);
    line(hist_line("uops", &uops));
    line(hist_line("n_guest", &guest));
    if dispatched == 0 {
        line("dispatches: not counted (build with --features sb-prof)".to_string());
        return out;
    }
    let fused: u64 = (160..=164).map(|k| kinds[k]).sum();
    line(format!(
        "dispatches {dispatched}: per trace insn {:.4}, fused {} ({:.2}% of dispatches)",
        dispatched as f64 / s.guest_in_traces.max(1) as f64,
        fused,
        pct(fused, dispatched)
    ));
    let mut rows: Vec<(u8, u64)> = (0..=255u8)
        .map(|k| (k, kinds[k as usize]))
        .filter(|r| r.1 > 0)
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (kind, n) in rows {
        line(format!(
            "kind {kind:3} {:<14} {n:>12} {:6.2}%",
            kind_name(kind),
            pct(n, dispatched)
        ));
    }
    for ((a, b), n) in pairs.iter().take(24) {
        line(format!(
            "pair {:<12} {:<12} {n:>10} {:6.2}%",
            kind_name(*a),
            kind_name(*b),
            pct(*n, dispatched)
        ));
    }
    let mut classes: Vec<(String, u64)> = Vec::new();
    for (w, n) in words {
        let c = class_of(*w);
        match classes.iter_mut().find(|e| e.0 == c) {
            Some(e) => e.1 += n,
            None => classes.push((c, *n)),
        }
    }
    classes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (c, n) in classes.iter().take(16) {
        line(format!("generic class {c:<18} {n:>10}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_arm::machine::sb::SbState;

    #[test]
    fn bins_cover_every_length_and_an_empty_state_reports_zeros() {
        assert_eq!(
            (bin(0), bin(4), bin(5), bin(128), bin(500)),
            (0, 0, 1, 7, 7)
        );
        let text = render(&SbState::default(), &[0; 256], &[], &[], 0);
        assert!(text.contains("window insns 0"));
        assert!(text.contains("not counted"));
    }

    #[test]
    fn the_dispatch_table_is_sorted_and_fused_kinds_are_counted() {
        let mut kinds = [0u64; 256];
        kinds[96] = 10;
        kinds[163] = 30;
        kinds[112] = 10;
        let text = render(
            &SbState::default(),
            &kinds,
            &[(0xE8BD_8010, 5), (0x0A00_0001, 2)],
            &[((96, 99), 7)],
            100,
        );
        assert!(text.contains("fused 30 (60.00% of dispatches)"));
        let at = |name: &str| text.find(name).unwrap();
        assert!(at("MOV_PAIR") < at("MOV_IMM") && at("MOV_IMM") < at("LDR_IMM"));
        assert!(text.contains("pair MOV_IMM"), "{text}");
        assert!(text.contains("generic class ldm pc"), "{text}");
        assert!(
            !text.contains("0a000001"),
            "no guest word is printed (D20): {text}"
        );
    }

    #[test]
    fn words_are_classed_by_their_encoding() {
        let cases = [
            (0xE12F_FF1E, "bx"),
            (0xE003_0291, "mul/mla"),
            (0xE0C0_1392, "long mul"),
            (0xE1D0_10B0, "half/dbl ld"),
            (0xE10F_0000, "mrs/msr/clz/dsp"),
            (0xE1A0_F00E, "dp pc"),
            (0xE591_F000, "ldr pc"),
            (0xE5C1_0000, "strb"),
            (0xE8BD_8010, "ldm pc"),
            (0x0A00_0001, "b cc"),
            (0xEB00_0001, "bl"),
            (0xEE01_0F10, "cdp/mcr/mrc"),
            (0xEF00_0000, "swi"),
        ];
        for (w, want) in cases {
            assert_eq!(class_of(w), want, "{w:08x}");
        }
    }
}
