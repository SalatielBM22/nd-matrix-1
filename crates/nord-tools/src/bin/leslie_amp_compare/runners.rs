//! Signal-path runners for `leslie_amp_compare` (firmware Leslie, native rotary, `LayerFxChain`).

use nord_core::fx::fw_leslie_tail::TailTaps;
use nord_core::fx::{AmpCabinet, FirmwareFx, FwLeslieE40, LayerFxChain, RingAdvance};
use nord_core::organ::{OrganLayer, RotarySpeed};
use std::sync::Arc;

pub fn run_fw(
    x: &[f32],
    skip: usize,
    ring: RingAdvance,
    tail: Option<Arc<TailTaps>>,
    words: [u32; 3],
    drive: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut l = FwLeslieE40::with_ring(ring);
    l.set_tail(tail);
    l.set_speed_words(words);
    l.set_drive(drive);
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = l.process(s, 0.0);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

pub fn run_native_rotary(
    x: &[f32],
    skip: usize,
    fs: f32,
    speed: RotarySpeed,
    close_mic: bool,
    drive: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut o = OrganLayer::new(fs);
    o.rotary_speed = speed;
    o.rotary_stop_mode = speed == RotarySpeed::Stop;
    o.rotary_close_mic = close_mic;
    o.rotary_drive = drive;
    o.rotary_drive_scaled = false;
    if std::env::var("NS4_CAB").is_ok_and(|v| v == "on") {
        o.rotary_cabinet = Some(nord_core::organ::rotary_cabinet::RotaryCabinet::new(fs));
    }
    // Warm up rotor speed so slow/fast/stop comparisons measure steady state
    // (ARM ramp: horn 1.04 s, rotor 5.67 s slow->fast; rotor 0.34 s slow->stop).
    let warmup = match speed {
        RotarySpeed::Slow => 0,
        RotarySpeed::Stop => (1.0 * f64::from(fs)) as usize,
        RotarySpeed::Fast => (6.5 * f64::from(fs)) as usize,
    };
    for _ in 0..warmup {
        let _ = o.process_external_rotary(0.0);
    }
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = o.process_external_rotary(s);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

pub fn run_fx(
    x: &[f32],
    skip: usize,
    fs: f32,
    cab: AmpCabinet,
    drive: f32,
    fw_amp: bool,
) -> (Vec<f32>, Vec<f32>) {
    let mut fx = LayerFxChain::new_native(fs);
    fx.amp_cabinet = cab;
    fx.amp_variation = false;
    fx.drive_amount = drive;
    let opts = FirmwareFx {
        amp: fw_amp,
        eq: false,
        compressor: false,
        to_rotary_no_drive: std::env::var("NS4_TR").is_ok_and(|v| v == "bypass"),
        ..Default::default()
    };
    fx.firmware_fx = opts;
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = fx.process_frame([s, s]);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{build_chord, measure};
    use nord_tools::leslie_probe::{speed_words, FS_DSP};

    #[test]
    fn runners_reproduce_reported_deltas_within_tolerance() {
        let fs = FS_DSP as f32;
        let x = build_chord((2.0 * FS_DSP) as usize, FS_DSP);
        let skip = (0.5 * FS_DSP) as usize;
        let slow = speed_words(0.73, 0.80);

        // Firmware 32-tap ADVANCE vs 8-pass sawtooth: sawtooth loses RMS and lifts 8-16 kHz.
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, None, slow, 0.0);
        let adv = measure("adv", &l, &r, FS_DSP);
        let (l, r) = run_fw(&x, skip, RingAdvance::PASS_RESET8, None, slow, 0.0);
        let rst = measure("rst", &l, &r, FS_DSP);
        assert!(
            adv.rms_db - rst.rms_db > 6.0 && rst.bands_db[4] - adv.bands_db[4] > 25.0,
            "adv={:.2} bril={:.1} rst={:.2} bril={:.1}",
            adv.rms_db,
            adv.bands_db[4],
            rst.rms_db,
            rst.bands_db[4]
        );

        // Native ToRotary drive 0.5 jumps ~+9.2 dB despite being a cabinet pass-through.
        let (l, r) = run_fx(&x, skip, fs, AmpCabinet::ToRotary, 0.0, false);
        let tr0 = measure("tr0", &l, &r, FS_DSP);
        let (l, r) = run_fx(&x, skip, fs, AmpCabinet::ToRotary, 0.5, false);
        let tr5 = measure("tr5", &l, &r, FS_DSP);
        let tr_jump = tr5.rms_db - tr0.rms_db;
        assert!(
            (tr_jump - 9.19).abs() < 0.75,
            "fx_to_rotary drive 0.5 jump {tr_jump:.2} dB"
        );

        // Engine Twin is ~10.1 dB below firmware Twin in presence (2-8 kHz).
        let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.0, false);
        let tw_eng = measure("tw_eng", &l, &r, FS_DSP);
        let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.0, true);
        let tw_fw = measure("tw_fw", &l, &r, FS_DSP);
        let tw_pres_delta = tw_eng.bands_db[3] - tw_fw.bands_db[3];
        assert!(
            (tw_pres_delta - (-10.1)).abs() < 1.5,
            "twin pres delta (eng - fw) {tw_pres_delta:.2} dB"
        );

        // Native rotary drive 0.5 jumps ~+7.7 dB RMS.
        let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, false, 0.0);
        let nr0 = measure("nr0", &l, &r, FS_DSP);
        let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, false, 0.5);
        let nr5 = measure("nr5", &l, &r, FS_DSP);
        let nr_jump = nr5.rms_db - nr0.rms_db;
        assert!(
            (nr_jump - 7.75).abs() < 1.0,
            "nat_rot drive 0.5 jump {nr_jump:.2} dB"
        );
    }

    #[test]
    fn fir0_notail_impulse_has_less_energy_and_steeper_bril_rolloff_than_native() {
        let mut imp = vec![0.0f32; 4096];
        imp[64] = 1.0;
        let ir_bands = |l: &[f32], r: &[f32]| {
            let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (*a + *b)).collect();
            crate::measure::band_energies_db(&mono, FS_DSP)
        };
        let (l, r) = run_fw(&imp, 0, RingAdvance::ADVANCE, None, [0; 3], 0.0);
        let fw = ir_bands(&l, &r);
        let (l, r) = run_native_rotary(&imp, 0, FS_DSP as f32, RotarySpeed::Stop, false, 0.0);
        let nat = ir_bands(&l, &r);
        assert!(
            nat[4] - fw[4] > 10.0,
            "expected native IR brighter in 8-16 kHz: nat={:.1} fw={:.1}",
            nat[4],
            fw[4]
        );
        assert!(
            (nat[4] - nat[3]).abs() < 2.0,
            "expected flat native IR pres->bril: pres={:.1} bril={:.1}",
            nat[3],
            nat[4]
        );
    }
}
