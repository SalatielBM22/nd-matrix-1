//! `--trace-smp-voice` of `lle_engine_run`: watches the SMP chip's voice-record window and
//! formats what it read and wrote (OQ50, `docs/research/a52-library-bind.md` s5).
//!
//! EMPIRICAL: the window base `0x92856` and the stride `0x36` come from the A:52 trace in that
//! document; they are not checked on another program. Hits are capped by `WATCH_LIMIT`, and a trace
//! that reached the cap is reported as truncated: it is a sample, not a count.

use nord_lle::arm::ArmHost;
use nord_lle::engine::LleEngine;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// First DM word of the watched voice-record window (EMPIRICAL, see the module note).
const WINDOW: u32 = 0x92856;
/// Words watched from [`WINDOW`].
const WINDOW_LEN: u32 = 0x200;
/// First DM word of the snapshot records: the window start minus 14, so that field index 32 of a
/// 54-word record lines up with `WINDOW` (EMPIRICAL: the earlier PR #768 reading of the step
/// fields at `-32/-31`; one A:52 run).
const RECORD_BASE: u32 = 0x92848;
/// Record stride in DM words (EMPIRICAL, see the module note).
const STRIDE: u32 = 0x36;
/// The four snapshot records fit in the watched window.
const _: () = assert!(RECORD_BASE + 3 * STRIDE + 54 <= WINDOW + WINDOW_LEN);
/// Hits kept per direction; the core stops recording there.
const WATCH_LIMIT: usize = 4096;

/// Arms the read and write watch on the SMP node; returns its node index.
pub fn arm<A: ArmHost>(e: &mut LleEngine<A>) -> Result<usize, String> {
    let i = e
        .node_names()
        .iter()
        .position(|n| n == "smp")
        .ok_or("--trace-smp-voice requires an SMP image")?;
    let core = e.bus.nodes_mut()[i]
        .core_mut()
        .ok_or("--trace-smp-voice: SMP node has no core")?;
    core.rwatch = WINDOW;
    core.rwatch_len = WINDOW_LEN;
    core.rwatch_on = true;
    core.watch = WINDOW;
    core.watch_len = WINDOW_LEN;
    core.watch_limit = WATCH_LIMIT;
    Ok(i)
}

/// `pc->addr xN` for the first 32 distinct read pairs.
fn read_summary(hits: &[(u32, u32)]) -> (usize, Vec<String>) {
    let mut pairs = BTreeMap::<(u32, u32), usize>::new();
    for &(pc, addr) in hits {
        *pairs.entry((pc, addr)).or_default() += 1;
    }
    let lines = pairs
        .iter()
        .take(32)
        .map(|((pc, addr), n)| format!("{pc:#x}->{addr:#x} x{n}"))
        .collect();
    (pairs.len(), lines)
}

/// `pc=value xN` for the first 16 distinct write pairs.
fn write_summary(hits: &[(u64, u32, u32)]) -> Vec<String> {
    let mut pairs = BTreeMap::<(u32, u32), usize>::new();
    for &(_, pc, value) in hits {
        *pairs.entry((pc, value)).or_default() += 1;
    }
    pairs
        .iter()
        .take(16)
        .map(|((pc, value), n)| format!("{pc:#x}={value:#x} x{n}"))
        .collect()
}

fn limit_note(len: usize) -> &'static str {
    if len >= WATCH_LIMIT {
        " (limit reached: a sample, not a count)"
    } else {
        ""
    }
}

/// Appends the trace report of node `i` to `out`.
pub fn report<A: ArmHost>(e: &mut LleEngine<A>, i: usize, out: &mut String) {
    let core = e.bus.nodes_mut()[i].core_mut().expect("checked by arm");
    let (distinct, reads) = read_summary(&core.rwatch_hits);
    let _ = writeln!(
        out,
        "SMP voice-record reads: {} captured, {distinct} distinct (PC->DM): [{}]{}",
        core.rwatch_hits.len(),
        reads.join(", "),
        limit_note(core.rwatch_hits.len())
    );
    let _ = writeln!(
        out,
        "SMP voice-record writes: {} captured; first PC=value pairs [{}]{}",
        core.watch_hits.len(),
        write_summary(&core.watch_hits).join(", "),
        limit_note(core.watch_hits.len())
    );
    let records: Vec<String> = (0..4)
        .map(|n| {
            let base = RECORD_BASE + n * STRIDE;
            let fields: Vec<String> = (0..STRIDE)
                .filter_map(|k| {
                    core.dm_peek(base + k)
                        .filter(|v| *v != 0)
                        .map(|v| format!("{}={v:08x}", k as i32 - 32))
                })
                .collect();
            format!("{base:#x} nonzero fields [{}]", fields.join(" "))
        })
        .collect();
    let _ = writeln!(
        out,
        "SMP voice-record snapshots (nonzero fields of 54-word records): [{}]",
        records.join("; ")
    );
    if let Some(chain) = core.epchain() {
        if let Some(flash) = &chain.flash {
            let _ = writeln!(
                out,
                "SMP sample flash: base word {:#x}, latch {:#x}, bank reads {:?}, outside {}, EP words in/out {}/{}",
                flash.base(),
                flash.latch(),
                flash.reads,
                flash.outside,
                chain.words_in,
                chain.words_out
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_grouped_by_pc_and_address_with_counts() {
        let hits = [(0x10, 0x92856), (0x10, 0x92856), (0x14, 0x9288c)];
        let (distinct, lines) = read_summary(&hits);
        assert_eq!(distinct, 2);
        assert_eq!(lines, ["0x10->0x92856 x2", "0x14->0x9288c x1"]);
    }

    #[test]
    fn the_read_summary_lists_at_most_32_pairs_but_counts_all() {
        let hits: Vec<(u32, u32)> = (0..40).map(|i| (i, 0x92856)).collect();
        let (distinct, lines) = read_summary(&hits);
        assert_eq!((distinct, lines.len()), (40, 32));
    }

    #[test]
    fn writes_are_grouped_by_pc_and_value() {
        let hits = [(1, 0x20, 7), (2, 0x20, 7), (3, 0x24, 9)];
        assert_eq!(write_summary(&hits), ["0x20=0x7 x2", "0x24=0x9 x1"]);
    }

    #[test]
    fn a_trace_at_the_cap_says_it_is_a_sample() {
        assert_eq!(limit_note(10), "");
        assert!(limit_note(WATCH_LIMIT).contains("sample"));
    }
}
