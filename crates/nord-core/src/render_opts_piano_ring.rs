//! The SMP ring scale switch of the shared firmware options (`--piano-smp-ring`).
//!
//! Reads the piano sample path as the SMP ring float (`2.0` per `y / 8192`, VERIFIED derivation
//! in `piano/downstream.rs`) so a `--piano-slew-fw` render lands on the LLE SMP lane
//! (`docs/research/piano-slew-ring-gap.md`, OQ20). Opt-in; plain field writes, safe between blocks.

use crate::engine::Stage4Engine;

/// Applies `--piano-smp-ring` to both piano layers.
pub fn apply_piano_smp_ring(engine: &mut Stage4Engine, on: bool) {
    engine.piano_a.smp_ring_scale = on;
    engine.piano_b.smp_ring_scale = on;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn the_switch_reaches_both_layers() {
        let mut e = Stage4Engine::new(48_000.0);
        assert!(!e.piano_a.smp_ring_scale && !e.piano_b.smp_ring_scale);
        apply_piano_smp_ring(&mut e, true);
        assert!(e.piano_a.smp_ring_scale && e.piano_b.smp_ring_scale);
        apply_piano_smp_ring(&mut e, false);
        assert!(!e.piano_a.smp_ring_scale && !e.piano_b.smp_ring_scale);
    }

    #[test]
    fn the_flag_parses_and_is_off_by_default() {
        assert!(!FirmwareOptions::default().piano_smp_ring);
        let o = FirmwareOptions::from_args(&args(&["--piano-smp-ring"])).unwrap();
        assert!(o.piano_smp_ring && o.summary().contains("piano-smp-ring"));
        let mut e = Stage4Engine::new(48_000.0);
        o.apply_to(&mut e);
        assert!(e.piano_a.smp_ring_scale && e.piano_b.smp_ring_scale);
        FirmwareOptions::default().apply_exact(&mut e);
        assert!(!e.piano_a.smp_ring_scale && !e.piano_b.smp_ring_scale);
    }
}
