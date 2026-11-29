//! The split digest lines of `lle_engine_run` (D268): which part of the digest a run differs in,
//! and, with `--delivery`, when each message reached its chip.

use nord_lle::arm::ArmHost;
use nord_lle::digest_parts::{content_digest, delivery_digest, delivery_passes};
use nord_lle::engine::LleEngine;
use std::fmt::Write as _;

/// `digest parts:` (host, ARM, counters), one `digest node` line per core and, when the engine
/// kept its message log (`LleEngine::record_messages`), the `delivery:` line.
pub fn lines<A: ArmHost>(e: &mut LleEngine<A>) -> String {
    let mut out = String::new();
    let parts = e.digest_parts();
    let _ = writeln!(
        out,
        "digest parts: host {:016x} arm {:016x} counters {:016x}",
        parts.host, parts.arm, parts.counters
    );
    for (name, d) in &parts.nodes {
        let _ = writeln!(out, "digest node {name} {d:016x}");
    }
    if let Some(log) = &e.msg_log {
        let _ = writeln!(
            out,
            "delivery: {} messages, pass-and-order digest {:016x}, content digest {:016x}, delivery pass first/p10/p50/p90/last {:?}",
            log.len(),
            delivery_digest(log),
            content_digest(log),
            delivery_passes(log)
        );
        if e.msg_log_dropped > 0 {
            let _ = writeln!(
                out,
                "delivery log TRUNCATED at {} messages, {} more were not logged: the delivery digests cover the first {} only",
                e.msg_log_cap,
                e.msg_log_dropped,
                log.len()
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_lle::arm::FakeArm;
    use nord_lle::engine::Precision;

    #[test]
    fn the_lines_show_the_parts_and_the_delivery_only_when_the_log_is_kept() {
        let mut e = LleEngine::new(FakeArm::default(), vec![], vec![], Precision::Exact).unwrap();
        e.run_ticks(3).unwrap();
        let plain = lines(&mut e);
        assert!(plain.starts_with("digest parts: host "), "{plain}");
        assert!(!plain.contains("delivery:"), "{plain}");
        e.record_messages();
        let kept = lines(&mut e);
        assert!(kept.contains("delivery: 0 messages"), "{kept}");
        assert!(kept.contains("first/p10/p50/p90/last None"), "{kept}");
        assert!(!kept.contains("TRUNCATED"), "{kept}");
        e.msg_log_dropped = 4;
        assert!(lines(&mut e).contains("TRUNCATED at"));
    }
}
