//! Golden render harness: proves the fast and live paths equal the exact render.
//!
//! The exact reference is the engine on the baseline tiers (`LleEngine`, interpreter on both
//! sides, single-thread `AudioBus`). For a fixed list of [`scenario`]s the harness
//!
//! 1. runs the reference with a [`tap::Tap`] on every chip and digests each chip stream and the
//!    host buffer ([`digest::StreamDigest`]: FNV-1a over sample bits, finite count, peak);
//! 2. compares them with the pinned digests ([`pin`], derived data in a git-ignored file);
//! 3. runs every execution combination the build offers ([`matrix`]): ARM tiers, SHARC tiers,
//!    the recorded ARM message stream replayed on `AudioBus` and on `ThreadedBus` with 1..=N
//!    threads, and demands the same digests.
//!
//! Worlds ([`world::World`]): [`synth::SynthWorld`] runs everywhere and tests the harness;
//! [`fw::FirmwareWorld`] reads the images of `load.rs` and is gated on `NS4_LLE_DIR`. A speed
//! tier never legitimately changes a digest; see `docs/research/golden-audio.md` for when a pin
//! may be regenerated.

pub mod cc_inject;
pub mod cli;
pub mod digest;
pub mod dm_dump;
pub mod fw;
pub mod keys_inject;
pub mod master_clock;
pub mod matrix;
pub mod pc_trace;
pub mod pin;
pub mod router_stats;
pub mod run;
pub mod rwatch;
pub mod scenario;
pub mod synth;
pub mod synth_tap;
pub mod tap;
pub mod tempo;
pub mod wav;
pub mod world;

#[cfg(test)]
mod arm_world_tests;
#[cfg(test)]
mod fw_tests;
#[cfg(test)]
mod harness_tests;

/// Prefix of the error a world gives when it cannot supply `Send` nodes (the replay rows are then
/// skipped, not failed).
pub const NO_SEND_NODES: &str = "no Send nodes";

#[cfg(test)]
mod tests {
    #[test]
    fn the_send_prefix_is_what_the_firmware_world_would_say() {
        assert!(format!("{}: SyNode", super::NO_SEND_NODES).starts_with(super::NO_SEND_NODES));
    }
}
