//! Runtime of the multi-block AOT prototype: the opt-in hook that runs generated straight-line
//! blocks (see `aot_lower.rs`, `aot_emit.rs`) in place of their interpreted steps, and the guard
//! that decides when that is exact.
//!
//! The generated module is compiled into this crate by `build.rs` when `NORD_SHARC_AOT_HOT` names
//! a file written by `sharc-aot --hot/--ranges`; without it `gen::blocks()` is empty and nothing
//! changes. With no block enabled, [`Core::run`] and [`Core::step`] are untouched (flag-off
//! output is bit-identical to the interpreter).
//!
//! Entry is decided per block, not per step: a bitmap of block start pcs is tested with one
//! compare (`aot_span == 0` while off). A block holds native batches and interpreter items
//! (`Core::step`); after every interpreter item the block checks that nothing it depends on
//! changed ([`AotSig`]) and, if it did, returns early with the exact interpreter state.
//!
//! | File | Content |
//! |---|---|
//! | `stats.rs` | [`AotHotStats`] and the counters of the enabled blocks |
//! | `guard.rs` | the entry guard (`aot_ready`) and its helpers |
//! | `enable.rs` | installing, listing and removing the enabled blocks |
//! | `run.rs` | the per-step hook and the block runner (`aot_try`, `run_aot`) |
use super::{Core, Fault};

mod enable;
mod guard;
mod run;
mod stats;
#[cfg(test)]
mod support;

pub use stats::AotHotStats;

mod gen {
    include!(concat!(env!("OUT_DIR"), "/aot_hot_gen.rs"));
}

/// One generated block: its pc range, step counts, the code bytes it was generated from and the
/// compiled function that executes it.
#[derive(Clone, Copy)]
pub(super) struct AotBlock {
    pub start: u32,
    pub last: u32,
    /// Instructions (= interpreter steps) of the whole block.
    pub steps: u32,
    /// Of those, the steps run natively (the rest are interpreter items).
    pub native: u32,
    /// The last item sets the pc itself (a flow or a loop-back), so a loop ending at `last` is
    /// handled by that item's tail.
    pub dynamic: bool,
    /// Little-endian bytes of the parcels `start..exit`.
    pub code: &'static [u8],
    /// Event-aware block (`aot2/events.rs`): an event due inside it does not refuse the entry.
    pub ev: bool,
    pub run: fn(&mut Core) -> Result<(), Fault>,
}

/// The enabled blocks (sorted by start) and their counters.
pub(super) struct AotHot {
    pub(super) blocks: Vec<AotBlock>,
    per_block: Vec<AotHotStats>,
    total: AotHotStats,
    fault: Option<Fault>,
}

/// The module `enable_aot_hot` and `aot_generated_ranges` pick from: the embedded module named by
/// the environment variable `NORD_SHARC_AOT_TAG` when set (so `sharc_jit_diff --aot-top` can diff
/// any embedded module), else the first one.
fn selected_blocks() -> &'static [AotBlock] {
    std::env::var("NORD_SHARC_AOT_TAG")
        .ok()
        .and_then(|t| gen::by_tag(&t))
        .unwrap_or_else(gen::blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_a_generated_module_embeds_no_block_and_no_tag() {
        assert!(gen::blocks().is_empty() && gen::tags().is_empty());
        assert!(gen::by_tag("any").is_none());
        assert!(selected_blocks().is_empty());
    }
}
