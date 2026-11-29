//! The text of a dispatch profile ([`UopProfile`]): the handlers by dispatch count, the exits per
//! handler, the instructions the `INTERP` uops ran, the most frequent pairs and the length of the
//! runs between exits. Counts and shares only, so two runs print the same text.
//!
//! OWNER: W2-DRIVE. `uop-report --profile` prints it on stderr; the numbers of the perf rows of
//! `docs/specs/sharc-uop.md` section 11 come from it.
use super::{kind_name, UopProfile};

/// Upper bounds of the run-length buckets; longer runs share the last one. ASSUMED: powers of two,
/// fine enough to tell the 2-step runs of branchy code from the 100-step runs of a straight pass.
const RUN_EDGES: [u32; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 256];

fn share(n: u64, total: u64) -> String {
    format!("{:5.1}%", 100.0 * n as f64 / total.max(1) as f64)
}

/// The profile as lines of text. `passes` turns totals into counts per pass; `top` is how many
/// rows each table lists.
fn profile_lines(p: &UopProfile, passes: u64, top: usize) -> Vec<String> {
    let per = |n: u64| n as f64 / passes.max(1) as f64;
    let total: u64 = p.dispatch.iter().map(|d| d.1).sum();
    let mut out = vec![format!(
        "profile: {total} dispatches, {:.1} per pass",
        per(total)
    )];
    out.push("dispatches by handler (per pass, share):".into());
    for (h, n) in p.dispatch.iter().take(top) {
        out.push(format!(
            "  {:<12} {:#06x} {:>10.1} {}",
            kind_name(*h),
            h,
            per(*n),
            share(*n, total)
        ));
    }
    out.push("exits other than Ok, by handler (Jump Fault Guard Smc Slow, per pass):".into());
    for (h, e) in p.exits.iter().take(top) {
        let f = |i: usize| format!("{:.1}", per(e[i]));
        out.push(format!(
            "  {:<12} {:#06x} {} {} {} {} {}",
            kind_name(*h),
            h,
            f(1),
            f(2),
            f(3),
            f(4),
            f(5)
        ));
    }
    let steps: u64 = p.interp.iter().map(|d| d.1).sum();
    out.push(format!(
        "interpreted steps by instruction class ({:.1} per pass):",
        per(steps)
    ));
    for (c, n) in p.interp.iter().take(top) {
        out.push(format!(
            "  {:<44} {:>10.1} {}",
            c,
            per(*n),
            share(*n, steps)
        ));
    }
    let pairs: u64 = p.pairs.iter().map(|d| d.1).sum();
    out.push(format!(
        "adjacent handler pairs ({:.1} per pass):",
        per(pairs)
    ));
    for ((a, b), n) in p.pairs.iter().take(top) {
        let name = format!("{} -> {}", kind_name(*a), kind_name(*b));
        out.push(format!(
            "  {:<28} {:>10.1} {}",
            name,
            per(*n),
            share(*n, pairs)
        ));
    }
    out.push(format!(
        "steps per block run (runs per pass, share of runs): {}",
        runs_text(p, passes)
    ));
    out
}

/// The run lengths bucketed by [`RUN_EDGES`], `1:n 2:n 3-4:n ... 257+:n`.
fn runs_text(p: &UopProfile, passes: u64) -> String {
    let mut counts = [0u64; RUN_EDGES.len() + 1];
    for (len, n) in &p.runs {
        let i = RUN_EDGES
            .iter()
            .position(|e| len <= e)
            .unwrap_or(RUN_EDGES.len());
        counts[i] += n;
    }
    let all: u64 = counts.iter().sum();
    let mut parts = Vec::new();
    for (i, n) in counts.iter().enumerate() {
        let lo = if i == 0 { 1 } else { RUN_EDGES[i - 1] + 1 };
        let label = match RUN_EDGES.get(i) {
            Some(hi) if *hi == lo => format!("{lo}"),
            Some(hi) => format!("{lo}-{hi}"),
            None => format!("{lo}+"),
        };
        if *n != 0 {
            parts.push(format!(
                "{label}:{:.1} ({})",
                *n as f64 / passes.max(1) as f64,
                share(*n, all).trim()
            ));
        }
    }
    parts.join(" ")
}

impl UopProfile {
    /// The profile as lines of text: `passes` turns totals into counts per pass, `top` is how many
    /// rows each table lists.
    pub fn lines(&self, passes: u64, top: usize) -> Vec<String> {
        profile_lines(self, passes, top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UopProfile {
        UopProfile {
            dispatch: vec![(1, 600), (0x301, 300), (0x400, 100)],
            exits: vec![(0x400, [0, 100, 0, 0, 0, 2])],
            pairs: vec![((1, 1), 400), ((0x301, 0x400), 50)],
            interp: vec![
                ("T1a DualMove/FloatAlu".into(), 500),
                ("T3a Move/DagMem".into(), 100),
            ],
            runs: vec![(1, 3), (5, 10), (300, 2)],
        }
    }

    #[test]
    fn the_text_lists_each_table_with_per_pass_counts_and_shares() {
        let t = profile_lines(&sample(), 10, 2).join("\n");
        assert!(t.contains("1000 dispatches, 100.0 per pass"), "{t}");
        assert!(
            t.contains("INTERP") && t.contains("60.0") && t.contains(" 60.0%"),
            "{t}"
        );
        assert!(
            !t.contains("JUMP         0x0400       10.0"),
            "top 2 only:\n{t}"
        );
        assert!(
            t.contains("JUMP         0x0400 10.0 0.0 0.0 0.0 0.2"),
            "{t}"
        );
        assert!(
            t.contains("T1a DualMove/FloatAlu") && t.contains("83.3%"),
            "{t}"
        );
        assert!(t.contains("INTERP -> INTERP") && t.contains("88.9%"), "{t}");
        assert!(
            t.contains("1:0.3 (20.0%)") && t.contains("5-8:1.0") && t.contains("257+:0.2"),
            "{t}"
        );
    }

    #[test]
    fn an_empty_profile_prints_headers_and_no_division_by_zero() {
        let t = profile_lines(&UopProfile::default(), 0, 5).join("\n");
        assert!(t.contains("0 dispatches") && !t.contains("NaN"), "{t}");
    }
}
