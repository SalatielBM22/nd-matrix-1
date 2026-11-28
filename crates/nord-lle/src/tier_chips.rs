//! Tier-capable chips: the nodes of `load::build_chips` wrapped as [`TierNode`]s, with the handles
//! the engine needs to switch tiers and read the timings.
//!
//! `load::build_chips` boots the same cores and wraps them with `wrap_node` on the interpreter.
//! A `Box<dyn BusNode>` hides the pass engine, so a node that must change tier is built here from
//! the same parts (`PassJob::from_preset`, `CoreNode::new`, the FX and tone taps of
//! `wrap_node`). Booting and presets are shared with `load` (`SLOTS`, `periph_for`).
//! TODO(lle4-audio): fold this into `load/mod.rs` (one `build_chips` with a tier) once that file is
//! free; the two share every line but the wrapper.

use crate::engine::ChipNode;
use crate::load::{periph_for, Images, SLOTS};
use crate::node::{NodeHandle, TierNode};
use crate::tiers::SharcTier;
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::BusNode;
use nord_sharc::runner::audio_bus_node::{CoreNode, OutTap};
use nord_sharc::runner::live_presets::{boot_core, preset_named, Preset};
use nord_sharc::runner::lle_system::{tone_tap, wrap_node, FX_EVERY, FX_FRAMES};
use nord_sharc::runner::pass_sched::{Engine, PassJob};

/// Chips in bus order and one handle per chip, same order.
pub struct TieredChips {
    pub chips: Vec<ChipNode>,
    pub handles: Vec<NodeHandle>,
}

/// The bus node of a booted `core` under `preset` (what `wrap_node` builds), as a [`TierNode`].
pub fn wrap_tiered(
    name: &str,
    core: Core,
    preset: &Preset,
    msgs: Vec<nord_sharc::runner::msg::Msg>,
) -> Result<(Box<dyn BusNode>, NodeHandle), String> {
    if preset.sy {
        let (n, h) = TierNode::other(wrap_node(name, core, preset, msgs, Engine::Interp)?);
        return Ok((Box::new(n), h));
    }
    let job = PassJob::from_preset(name, core, preset, msgs, Engine::Interp);
    let node = match preset.fx {
        Some(fx) => CoreNode::new(
            job,
            Some((fx.input_base, FX_FRAMES)),
            OutTap::of_fx(&fx),
            FX_EVERY,
        ),
        None => CoreNode::new(job, None, tone_tap(), 1),
    };
    let (n, h) = TierNode::pass(node);
    Ok((Box::new(n), h))
}

/// `load::build_chips` with tier-capable nodes, each asked for `tier` (SY and SMP stay on the
/// interpreter and say so in their report).
pub fn build_tiered_chips(images: &Images, tier: SharcTier) -> Result<TieredChips, String> {
    let mut chips = Vec::new();
    let mut handles = Vec::new();
    for (i, data) in &images.chips {
        let (comm, core, _, _, preset, name) = SLOTS[*i];
        let p = preset_named(preset).ok_or_else(|| format!("no preset {preset}"))?;
        let c = boot_core(data, &p, &periph_for(preset)).map_err(|e| format!("{name}: {e}"))?;
        let (node, handle) = wrap_tiered(name, c, &p, vec![])?;
        handle.request(tier);
        chips.push(ChipNode {
            comm,
            core,
            name: name.into(),
            node,
        });
        handles.push(handle);
    }
    Ok(TieredChips { chips, handles })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mailbox_chip_keeps_the_shape_wrap_node_gives_it() {
        for (preset, frames, every) in [("pno", 0, 1), ("org", 0, 1), ("fx1", FX_FRAMES, FX_EVERY)]
        {
            let p = preset_named(preset).unwrap();
            let (mut t, _) = wrap_tiered("n", Core::new(&[]), &p, vec![]).unwrap();
            let w = wrap_node("n", Core::new(&[]), &p, vec![], Engine::Interp).unwrap();
            assert_eq!(
                (t.in_frames(), t.every(), t.core_mut().is_some()),
                (frames, every, true),
                "{preset}"
            );
            assert_eq!((t.in_frames(), t.every()), (w.in_frames(), w.every()));
        }
    }

    #[test]
    fn sy_and_smp_chips_are_wrapped_but_never_leave_the_interpreter() {
        for preset in ["sy", "smp"] {
            let p = preset_named(preset).unwrap();
            let (n, h) = wrap_tiered("s", Core::new(&[]), &p, vec![]).unwrap();
            h.request(SharcTier::Uop);
            assert_eq!(n.in_frames(), 0);
            assert_eq!(h.report("s").effective, SharcTier::Interp);
        }
    }

    #[test]
    fn no_images_build_no_chips() {
        let im = Images {
            arm: None,
            chips: vec![],
            missing: vec![],
        };
        let t = build_tiered_chips(&im, SharcTier::Uop).unwrap();
        assert!(t.chips.is_empty() && t.handles.is_empty());
    }
}
