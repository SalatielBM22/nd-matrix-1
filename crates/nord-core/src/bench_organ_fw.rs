//! Bench workloads with a firmware organ stage running (TD-15, bean `ns4-4wzo`).
//!
//! The B3 Bass (D71), Farfisa (D74) and B3 processor stages are opt-in and run the firmware
//! routines, so their cost is about a fixed number of operations per DSP call whatever the keys.
//! These engines are the `typical` workload (Scene I, 10 keys held, default FX) with Organ A
//! switched to the model and the stage on: `ns4 bench --scenario organ-bass` / `organ-farfisa` /
//! `organ-b3` / `organ-b3-fast` measure the block cost against the 0.8 ms budget of the PRD.

use crate::engine::Stage4Engine;
use crate::organ::{OrganModel, ToneWheelSource};

/// The typical engine with Organ A on the Bass (`bass`) or Farfisa stage; `exact` picks the bit
/// identical Bass routines (the hashes of D294 and D296 belong to them), else the fast f64 ones.
pub fn organ_fw_engine(sample_rate: f32, bass: bool, exact: bool) -> Stage4Engine {
    let mut e = Stage4Engine::new(sample_rate);
    let o = &mut e.organ_a;
    if bass {
        o.model = OrganModel::B3;
        o.b3_bass_mode = true;
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.set_b3_bass_exact(exact);
        o.set_b3_bass_processor(true);
    } else {
        o.model = OrganModel::Farfisa;
        o.tonewheel_source = ToneWheelSource::FarfisaWheels;
        o.set_farfisa_processor(true);
    }
    press_chord(&mut e);
    e
}

/// The typical engine with Organ A on the B3 processor stage (`--b3-processor on`); `fast` picks
/// the f64 routines (`--b3-processor-fast on`).
pub fn organ_b3_fw_engine(sample_rate: f32, fast: bool) -> Stage4Engine {
    let mut e = Stage4Engine::new(sample_rate);
    let o = &mut e.organ_a;
    o.model = OrganModel::B3;
    o.tonewheel_source = ToneWheelSource::B3Wheels;
    o.set_b3_processor_fast(fast);
    o.set_b3_processor(true);
    press_chord(&mut e);
    e
}

/// The same 10 note chord as `typical_engine`.
fn press_chord(e: &mut Stage4Engine) {
    for note in 55..65 {
        e.handle_midi(crate::midi::MidiEvent::NoteOn {
            channel: 0,
            note,
            velocity: 100,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{run_engine, typical_engine, BenchConfig, Scenario};

    fn cfg() -> BenchConfig {
        BenchConfig {
            scenario: Scenario::OrganBass,
            warmup_blocks: 20,
            blocks: 40,
            multi_out: true,
            ..BenchConfig::default()
        }
    }

    #[test]
    fn the_stage_runs_and_changes_the_output_of_the_typical_workload() {
        let typical = run_engine(cfg(), typical_engine(48_000.0));
        for bass in [true, false] {
            let status = if bass {
                crate::organ::b3_bass_firmware_status()
            } else {
                crate::organ::farfisa_firmware_status()
            };
            if !matches!(status, Ok(true)) {
                // the stages need the user's OS update file (`NS4_WAVE_TABLES`, D128)
                eprintln!("no OS update file: skipping the firmware stage workload (bass {bass})");
                continue;
            }
            let r = run_engine(cfg(), organ_fw_engine(48_000.0, bass, true));
            assert!(r.all_finite && r.peak > 0.0);
            assert_ne!(r.hash, typical.hash, "bass {bass}");
        }
    }

    #[test]
    fn the_b3_processor_workload_runs_its_stage() {
        if !matches!(crate::organ::b3_bass_firmware_status(), Ok(true)) {
            eprintln!("no OS update file: skipping the B3 processor workload");
            return;
        }
        let e = organ_b3_fw_engine(48_000.0, false);
        assert!(e.organ_a.b3_processor_on() && e.organ_a.b3_firmware_loaded());
        let r = run_engine(cfg(), e);
        assert!(r.all_finite && r.peak > 0.0);
        assert_ne!(r.hash, run_engine(cfg(), typical_engine(48_000.0)).hash);
        // the fast routines round differently, so the stage output is not bit identical
        let fast = run_engine(cfg(), organ_b3_fw_engine(48_000.0, true));
        assert!(fast.all_finite && fast.peak > 0.0 && fast.hash != r.hash);
    }
}
