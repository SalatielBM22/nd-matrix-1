//! `FirmwareFx::mod_call_rate`: the A-Pan, Tremolo and Mod 2 stages make one call per 2 frames,
//! so their LFO phase words advance twice as fast (`docs/research/fx-mod-call-rate.md`).

use super::*;

/// Phase word offsets from `I1` (the word that moves by the rate word each call,
/// `tools/fx_mod_call_rate.py advance`).
const MOD1_PHASE: i32 = -0x1F;
const CHORUS_PHASE: i32 = -24;
const VIBE_PHASE: i32 = -25;

fn chain(short: bool) -> LayerFxChain {
    let mut fx = LayerFxChain::new_native(crate::organ::FIRMWARE_FRAME_RATE_HZ as f32);
    fx.firmware_fx = FirmwareFx {
        mod1: true,
        mod2: true,
        mod_call_rate: short,
        ..FirmwareFx::OFF
    };
    fx
}

fn mod2_phase(fx: &LayerFxChain, ty: u8) -> u32 {
    let at = |off: i32| (off + 0x20) as usize;
    match ty {
        4 | 5 => fx.fw_mod2.as_ref().unwrap().core().word(CHORUS_PHASE),
        6 | 7 => fx.fw_vibe.as_ref().unwrap().state().ctx[at(VIBE_PHASE)],
        _ => {
            let off = match ty {
                0 => -23,
                1 => -31,
                2 | 3 => -19,
                8 | 9 => -8,
                _ => -10,
            };
            fx.fw_law.as_ref().unwrap().state().1.ctx[at(off)]
        }
    }
}

/// Phase advance over 400 frames, after 4 frames that build the stage.
fn advance(
    run: impl Fn(&mut LayerFxChain),
    read: impl Fn(&LayerFxChain) -> u32,
    short: bool,
) -> u32 {
    let mut fx = chain(short);
    (0..4).for_each(|_| run(&mut fx));
    let start = read(&fx);
    (0..400).for_each(|_| run(&mut fx));
    read(&fx).wrapping_sub(start)
}

#[test]
fn every_mod2_type_advances_its_phase_twice_as_fast() {
    for ty in 0..12u8 {
        let run = |fx: &mut LayerFxChain| {
            fx.mod2_type = Mod2Type::Chorus;
            fx.mod2_type_raw = Some(ty);
            fx.mod2_rate_raw = Some(64);
            fx.mod2_amount = 0.5;
            fx.process_mod2(0.3, -0.2, 0.0);
        };
        let long = advance(run, |fx| mod2_phase(fx, ty), false);
        let short = advance(run, |fx| mod2_phase(fx, ty), true);
        assert_ne!(long, 0, "type {ty}");
        assert_eq!(short, 2 * long, "type {ty}");
    }
}

#[test]
fn a_pan_and_tremolo_advance_one_rate_word_per_two_frames() {
    // rate 64: 12800 + 16384 * 64 = 0x103200, the ARM word on synth, organ and piano rows
    for ty in 0..4u8 {
        let run = |fx: &mut LayerFxChain| {
            fx.mod1_type = Mod1Type::Tremolo;
            fx.mod1_type_raw = Some(ty);
            fx.mod1_rate_raw = Some(64);
            fx.mod1_amount = 0.5;
            fx.process_mod1(0.3, -0.2, 0.0);
        };
        let read = |fx: &LayerFxChain| {
            let (_, words) = fx.fw_mod1.as_ref().unwrap().live_words();
            words.iter().rfind(|w| w.0 == MOD1_PHASE).unwrap().1
        };
        assert_eq!(advance(run, read, false), 100 * 0x10_3200, "type {ty}");
        assert_eq!(advance(run, read, true), 200 * 0x10_3200, "type {ty}");
    }
}

#[test]
fn the_stage_latency_is_one_call() {
    for (short, latency) in [(false, 4), (true, 2)] {
        let mut fx = chain(short);
        fx.mod2_type = Mod2Type::Chorus;
        fx.mod2_type_raw = Some(4);
        fx.mod2_rate_raw = Some(64);
        fx.mod2_amount = 0.5;
        let y: Vec<[f32; 2]> = (0..8).map(|_| fx.process_mod2(1.0, 1.0, 0.0)).collect();
        assert!(y[..latency].iter().all(|f| *f == [0.0; 2]), "short {short}");
        assert!(y[latency..].iter().all(|f| *f != [0.0; 2]), "short {short}");
    }
}
