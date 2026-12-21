//! Head-to-head comparison of the oracle-exact firmware Leslie (`FwLeslieE40`, `0x1256AD` +
//! `0x1237F8`, optionally with the 370-tap SHARC+ FIR0 tail via `NS4_LESLIE_TAIL`) against the
//! native engine rotary (`OrganLayer::process_external_rotary`) and native `LayerFxChain`
//! (`fx.rs`: `ToRotary`, `Twin`, `JC`, `Small`, engine vs firmware amp stage) on identical input.
//!
//! No firmware bytes are embedded. Run with:
//! `NS4_LESLIE_TAIL=/path/to/leslie_tail.bin CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 run --release -p nord-tools --bin leslie_amp_compare`

mod measure;
mod runners;

use measure::{band_energies_db, build_chord, measure, print_row};
use nord_core::fx::fw_leslie_tail::TailTaps;
use nord_core::fx::{AmpCabinet, RingAdvance};
use nord_core::organ::RotarySpeed;
use nord_tools::leslie_probe::{speed_words, FS_DSP};
use runners::{run_fw, run_fx, run_native_rotary};

fn main() {
    let tail = TailTaps::from_env();
    println!("NS4_LESLIE_TAIL loaded: {}", tail.is_some());
    let secs = 4.0;
    let skip_s = 1.0;
    let n = (secs * FS_DSP) as usize;
    let skip = (skip_s * FS_DSP) as usize;
    let x = build_chord(n, FS_DSP);
    let slow = speed_words(0.73, 0.80);
    let fast = speed_words(6.4, 7.0);

    println!(
        "{:<22} {:>6} {:>6} {:>5} | {:>6} {:>6} {:>6} {:>6} {:>6} | {:>5} {:>5} {:>5}",
        "case", "rms", "peak", "width", "sub", "low", "mid", "pres", "bril", "amL", "hzL", "p2pL"
    );
    let (dry_l, dry_r) = (x[skip..].to_vec(), x[skip..].to_vec());
    print_row(&measure("dry_input", &dry_l, &dry_r, FS_DSP));

    let mut fw_slow_m = None;
    let mut fw_fast_m = None;
    if tail.is_some() {
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), [0; 3], 0.0);
        print_row(&measure("fw_adv_tail_stop", &l, &r, FS_DSP));
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), slow, 0.0);
        let m = measure("fw_adv_tail_slow", &l, &r, FS_DSP);
        print_row(&m);
        fw_slow_m = Some(m);
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), fast, 0.0);
        let m = measure("fw_adv_tail_fast", &l, &r, FS_DSP);
        print_row(&m);
        fw_fast_m = Some(m);
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), fast, 0.5);
        print_row(&measure("fw_adv_tail_fast_d05", &l, &r, FS_DSP));
    }

    let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, None, slow, 0.0);
    print_row(&measure("fw_adv_notail_slow", &l, &r, FS_DSP));
    let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, None, fast, 0.0);
    print_row(&measure("fw_adv_notail_fast", &l, &r, FS_DSP));
    let (l, r) = run_fw(&x, skip, RingAdvance::PASS_RESET8, None, slow, 0.0);
    print_row(&measure("fw_reset8_slow", &l, &r, FS_DSP));

    let fs = FS_DSP as f32;
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Stop, false, 0.0);
    print_row(&measure("nat_rot_stop_norm", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, false, 0.0);
    let nat_slow_m = measure("nat_rot_slow_norm", &l, &r, FS_DSP);
    print_row(&nat_slow_m);
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, false, 0.0);
    let nat_fast_m = measure("nat_rot_fast_norm", &l, &r, FS_DSP);
    print_row(&nat_fast_m);
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, true, 0.0);
    print_row(&measure("nat_rot_slow_close", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, true, 0.0);
    print_row(&measure("nat_rot_fast_close", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, false, 0.5);
    print_row(&measure("nat_rot_fast_d05", &l, &r, FS_DSP));

    for (name, cab, drive, fw_amp) in [
        ("fx_to_rotary_d0", AmpCabinet::ToRotary, 0.0, false),
        ("fx_to_rotary_d05", AmpCabinet::ToRotary, 0.5, false),
        ("fx_twin_eng_d0", AmpCabinet::Twin, 0.0, false),
        ("fx_twin_fw_d0", AmpCabinet::Twin, 0.0, true),
        ("fx_twin_eng_d05", AmpCabinet::Twin, 0.5, false),
        ("fx_twin_fw_d05", AmpCabinet::Twin, 0.5, true),
        ("fx_jc_eng_d0", AmpCabinet::Jc, 0.0, false),
        ("fx_jc_fw_d0", AmpCabinet::Jc, 0.0, true),
        ("fx_small_eng_d0", AmpCabinet::Small, 0.0, false),
        ("fx_small_fw_d0", AmpCabinet::Small, 0.0, true),
    ] {
        let (l, r) = run_fx(&x, skip, fs, cab, drive, fw_amp);
        print_row(&measure(name, &l, &r, FS_DSP));
    }

    if let (Some(fs_m), Some(ff_m)) = (fw_slow_m, fw_fast_m) {
        println!("\n=== Per-band delta: native_rotary - fw_adv_tail (dB) ===");
        for (label, nat, fw) in [("slow", &nat_slow_m, &fs_m), ("fast", &nat_fast_m, &ff_m)] {
            println!(
                "{label}: rms {:+.2}, sub {:+.2}, low {:+.2}, mid {:+.2}, pres {:+.2}, bril {:+.2}",
                nat.rms_db - fw.rms_db,
                nat.bands_db[0] - fw.bands_db[0],
                nat.bands_db[1] - fw.bands_db[1],
                nat.bands_db[2] - fw.bands_db[2],
                nat.bands_db[3] - fw.bands_db[3],
                nat.bands_db[4] - fw.bands_db[4],
            );
        }
    }

    println!("\n=== FIR0 impulse response (dB energy per band, 4096 samples) ===");
    let mut imp = vec![0.0f32; 4096];
    imp[64] = 1.0;
    let print_ir = |label: &'static str, l: &[f32], r: &[f32]| {
        let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (*a + *b)).collect();
        let e: f64 = mono.iter().map(|v| f64::from(*v).powi(2)).sum();
        let b = band_energies_db(&mono, FS_DSP);
        println!(
            "{:<22} E={:7.2} dB | sub {:6.1} low {:6.1} mid {:6.1} pres {:6.1} bril {:6.1}",
            label,
            10.0 * e.max(1e-24).log10(),
            b[0],
            b[1],
            b[2],
            b[3],
            b[4]
        );
    };
    if tail.is_some() {
        let (l, r) = run_fw(&imp, 0, RingAdvance::ADVANCE, tail, [0; 3], 0.0);
        print_ir("ir_fw_adv_tail", &l, &r);
    }
    let (l, r) = run_fw(&imp, 0, RingAdvance::ADVANCE, None, [0; 3], 0.0);
    print_ir("ir_fw_adv_notail", &l, &r);
    let (l, r) = run_fw(&imp, 0, RingAdvance::PASS_RESET8, None, [0; 3], 0.0);
    print_ir("ir_fw_reset8", &l, &r);
    let (l, r) = run_native_rotary(&imp, 0, fs, RotarySpeed::Stop, false, 0.0);
    print_ir("ir_nat_rot_norm", &l, &r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_words_match_slow_and_fast_targets() {
        assert_eq!(speed_words(0.73, 0.80), [0x22b00, 0x26000, 0x15d00]);
        assert!(speed_words(6.4, 7.0)[1] > speed_words(0.73, 0.80)[1]);
    }
}
