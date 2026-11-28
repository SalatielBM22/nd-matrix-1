// Declaration-only crate root: the SHARC ADSP-214xx VISA decoder (Track B test oracle, see
// `docs/specs/sharc-core.md`).
pub mod audio_clock;
pub mod core;
pub mod cpu_clock;
pub mod harness;
pub mod runner;
pub mod scheduler;
pub mod visa;
