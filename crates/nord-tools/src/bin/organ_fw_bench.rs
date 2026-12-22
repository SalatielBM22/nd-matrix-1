//! CPU cost of the firmware organ stages (B3 Bass, B3, Farfisa): seconds of CPU per second of audio.
//!
//! `cargo run --release -p nord-tools --bin organ_fw_bench` (research s17, TD-15). One chord of
//! three keys is held for 4 s of 48 kHz audio; the figure is `wall time / audio time`.

use std::time::Instant;

use nord_core::organ::{OrganLayer, OrganModel, ToneWheelSource};

/// The measured stage.
#[derive(Debug, Clone, Copy)]
enum Stage {
    /// The B3 Bass stage; `exact` picks the bit identical routines, else the fast f64 ones.
    Bass {
        exact: bool,
    },
    /// The B3 stage; `fast` picks the f64 routines (`--b3-processor-fast on`).
    B3 {
        fast: bool,
    },
    Farfisa,
}

fn layer(stage: Stage) -> OrganLayer {
    let mut o = OrganLayer::new(48_000.0);
    o.rotary_enabled = false;
    let loaded = match stage {
        Stage::Bass { exact } => {
            o.model = OrganModel::B3;
            o.b3_bass_mode = true;
            o.tonewheel_source = ToneWheelSource::B3Wheels;
            o.set_b3_bass_exact(exact);
            o.set_b3_bass_processor(true);
            o.b3_bass_firmware_loaded()
        }
        Stage::B3 { fast } => {
            o.model = OrganModel::B3;
            o.set_b3_processor_fast(fast);
            o.tonewheel_source = ToneWheelSource::B3Wheels;
            o.set_b3_processor(true);
            o.b3_firmware_loaded()
        }
        Stage::Farfisa => {
            o.model = OrganModel::Farfisa;
            o.tonewheel_source = ToneWheelSource::FarfisaWheels;
            o.set_farfisa_processor(true);
            o.farfisa_firmware_loaded()
        }
    };
    if !loaded {
        // D128: the stages are built from the user's OS update file (`NS4_WAVE_TABLES`)
        eprintln!("no OS update file: the firmware stage is off, the figure below is not its cost");
    }
    for k in [60, 64, 67] {
        o.note_on(k);
    }
    o
}

/// Renders `frames` frames of one stage; returns (peak, FNV hash of every output sample).
fn render(stage: Stage, frames: usize) -> (f32, u64) {
    let mut o = layer(stage);
    let mut peak = 0.0f32;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for _ in 0..frames {
        let f = o.render_frame();
        peak = peak.max(f[0].abs());
        for v in f {
            hash = (hash ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3);
        }
    }
    (peak, hash)
}

fn main() {
    let frames = 4 * 48_000;
    for (name, stage) in [
        ("b3 bass", Stage::Bass { exact: true }),
        ("b3 bass fast", Stage::Bass { exact: false }),
        ("b3", Stage::B3 { fast: false }),
        ("b3 fast", Stage::B3 { fast: true }),
        ("farfisa", Stage::Farfisa),
    ] {
        let t = Instant::now();
        let (peak, hash) = render(stage, frames);
        let cpu = t.elapsed().as_secs_f64() / 4.0;
        println!("{name}: {cpu:.3} s CPU per second of audio (peak {peak:.4}, fnv {hash:#018x})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage_sounds_and_renders_deterministically() {
        for stage in [
            Stage::Bass { exact: true },
            Stage::B3 { fast: false },
            Stage::B3 { fast: true },
            Stage::Farfisa,
        ] {
            let (peak, hash) = render(stage, 2_000);
            assert!(peak > 0.0 && peak.is_finite(), "{stage:?}");
            assert_eq!(render(stage, 2_000), (peak, hash), "{stage:?}");
        }
    }
}
