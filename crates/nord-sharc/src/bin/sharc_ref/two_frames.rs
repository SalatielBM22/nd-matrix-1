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

/// L and R of the plain slice and of the packed slice over the scenario, with the voice's output
/// word (`rec+0x33`, `M4` of the accumulation, `sy-smp-audio.md` s5) set to `offset`.
fn run_at(data: &[u8], offset: u32) -> [Vec<f32>; 4] {
    // word 40 of the frame is word 0 of the second slice
    let left = 0x9_32CA + offset;
    let captures = format!(
        "capture L {left:#x} 1\ncapture R {:#x} 1\ncapture PL {:#x} 1\ncapture PR {:#x} 1\n",
        left + 1,
        left + 40,
        left + 41
    );
    let text = SCENARIO
        .replace("loop 240\n", &format!("poke 0x92433 {offset}\nloop 240\n"))
        .replace("capture L 0x932ca 1\ncapture R 0x932cb 1\n", &captures);
    let mut runner = exec::Runner::new(data, false);
    runner.exec(&script::parse_script(&text).unwrap()).unwrap();
    ["L", "R", "PL", "PR"].map(|name| {
        let s = runner.render.series.iter().find(|s| s.name == name);
        s.unwrap().samples.clone()
    })
}

#[test]
fn the_packed_slice_holds_the_frame_halfway_to_the_next_interrupt() {
    let image = std::env::var_os("NS4_LLE_DIR")
        .map(|d| std::path::PathBuf::from(d).join("SY/core1_sram.bin"));
    let Some(data) = image.and_then(|p| std::fs::read(p).ok()) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or without SY/core1_sram.bin");
        return;
    };
    // words 0, 2 and 4 of a slice: synth layers A, B and C
    for offset in [0, 2, 4] {
        let [l, r, pl, pr] = run_at(&data, offset);
        for (side, plain, packed) in [("L", &l, &pl), ("R", &r, &pr)] {
            let mut apart = 0.0f32;
            for n in 20..230 {
                let mid = 0.5 * (plain[n] + plain[n + 1]);
                assert!(
                    (unpacked(packed[n]) - mid).abs() < 6e-3,
                    "word {offset} {side}, interrupt {n}: {} is not between {} and {}",
                    unpacked(packed[n]),
                    plain[n],
                    plain[n + 1]
                );
                apart = apart.max((plain[n + 1] - plain[n]).abs());
            }
            // the frames are far enough apart for the midpoint to differ from both
            assert!(apart > 0.08, "word {offset} {side}: {apart}");
        }
    }
}
