//! The piano stream edge switch of the shared firmware options (`--piano-stream-edges`).
//!
//! The SMP voice's samples at the start and the loop seam of a `.npno` stroke
//! (`piano/stream_edge.rs`, `docs/research/piano-stream-edges.md`). Opt-in (D22); plain field
//! writes, safe between blocks.

use crate::engine::Stage4Engine;

/// Applies `--piano-stream-edges` to both piano layers.
pub fn apply_piano_stream_edges(engine: &mut Stage4Engine, on: bool) {
    engine.piano_a.firmware_stream_edges = on;
    engine.piano_b.firmware_stream_edges = on;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    #[test]
    fn the_switch_reaches_both_layers_and_is_off_by_default() {
        let mut e = Stage4Engine::new(48_000.0);
        assert!(!e.piano_a.firmware_stream_edges && !e.piano_b.firmware_stream_edges);
        apply_piano_stream_edges(&mut e, true);
        assert!(e.piano_a.firmware_stream_edges && e.piano_b.firmware_stream_edges);
        apply_piano_stream_edges(&mut e, false);
        assert!(!e.piano_a.firmware_stream_edges && !e.piano_b.firmware_stream_edges);
    }

    #[test]
    fn the_flag_parses_and_shows_in_the_summary() {
        let o = FirmwareOptions::from_args(&["--piano-stream-edges".to_string()]).unwrap();
        assert!(o.piano_stream_edges && o.summary().contains("piano-stream-edges"));
        let mut e = Stage4Engine::new(48_000.0);
        o.apply_to(&mut e);
        assert!(e.piano_a.firmware_stream_edges && e.piano_b.firmware_stream_edges);
    }
}
