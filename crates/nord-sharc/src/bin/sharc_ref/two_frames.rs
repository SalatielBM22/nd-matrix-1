//! One SY audio interrupt renders **two** output frames: the first 40 word slice of the frame holds
//! the voice's source at `pos`, the second (packed) slice the source at `pos + step`, and `pos`
//! then advances by `2 step` (`docs/research/sy-pitch-sport3.md`). This is why the SY runs one
//! interrupt per pass of two frames when the voice cores write its pitch table.
//!
//! Needs the local SY image (`NS4_LLE_DIR/SY/core1_sram.bin`); prints `SKIPPED` without it.

use super::{exec, script};

/// The committed one-voice sine scenario (`e = 0x0800`, 0.625 source frames per interrupt).
const SCENARIO: &str = include_str!("../../../../../tools/oracle_scenarios/sy_voice_sine.scn");

/// The packed form of a sample: the bits shifted right by one below a slice marker in bit 31.
fn unpacked(packed: f32) -> f32 {
    f32::from_bits(packed.to_bits() << 1)
}

#[test]
fn a_packed_word_is_its_sample_shifted_right_by_one() {
    for v in [0.25f32, -0.4375, 0.125] {
        for marker in [0u32, 0x8000_0000] {
            let packed = f32::from_bits(marker | (v.to_bits() >> 1));
            assert_eq!(unpacked(packed), v);
        }
    }
}

#[test]
fn the_packed_slice_holds_the_frame_halfway_to_the_next_interrupt() {
    let image = std::env::var_os("NS4_LLE_DIR")
        .map(|d| std::path::PathBuf::from(d).join("SY/core1_sram.bin"));
    let Some(data) = image.and_then(|p| std::fs::read(p).ok()) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or without SY/core1_sram.bin");
        return;
    };
    // word 40 of the frame is word 0 of the second slice
    let text = SCENARIO.replace(
        "capture L 0x932ca 1\n",
        "capture L 0x932ca 1\ncapture P 0x932f2 1\n",
    );
    let mut runner = exec::Runner::new(&data, false);
    runner.exec(&script::parse_script(&text).unwrap()).unwrap();
    let series = |name: &str| {
        let s = runner.render.series.iter().find(|s| s.name == name);
        s.unwrap().samples.clone()
    };
    let (l, p) = (series("L"), series("P"));
    let (mut apart, frames) = (0.0f32, 20..230);
    for n in frames {
        let mid = 0.5 * (l[n] + l[n + 1]);
        assert!(
            (unpacked(p[n]) - mid).abs() < 6e-3,
            "interrupt {n}: {} is not between {} and {}",
            unpacked(p[n]),
            l[n],
            l[n + 1]
        );
        apart = apart.max((l[n + 1] - l[n]).abs());
    }
    // the frames are far enough apart for the midpoint to be a different value from both
    assert!(apart > 0.08, "{apart}");
}
