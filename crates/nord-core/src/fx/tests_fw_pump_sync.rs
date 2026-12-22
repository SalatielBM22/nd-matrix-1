//! Firmware PUMP (`FirmwareFx::mod1`, `kFx1Type` 10, 11) driven by the Master Clock word.

use super::*;

fn pump(ty: u8, beats: Option<f32>, bpm: f32) -> LayerFxChain {
    let mut fx = LayerFxChain::new(48_000.0);
    fx.firmware_fx = FirmwareFx {
        pump: true,
        ..FirmwareFx::OFF
    };
    fx.mod1_type = Mod1Type::Pump;
    fx.mod1_type_raw = Some(ty);
    fx.mod1_rate_raw = Some(73); // A:25 Sidechain Whl II
    fx.mod1_amount = 1.0;
    fx.mod1_sync_beats = beats;
    fx.clock_bpm = bpm;
    fx
}

fn gains(fx: &mut LayerFxChain, n: usize) -> Vec<f32> {
    (0..n)
        .map(|_| fx.process_mod1(1.0, 1.0, 1.0 / 48_000.0)[0])
        .collect()
}

/// Duck rate in Hz over `g` at 48 kHz: the gain falls by more than 0.5 within 600 frames (the
/// duck ramp is about 1,000 frames of the 4 ms law at this rate), then 2,000 frames of dead time. The first 2,000 frames
/// (latency, start phase) are skipped.
fn duck_hz(g: &[f32]) -> f64 {
    let (mut n, mut i) = (0, 2_000);
    while i + 600 < g.len() {
        if g[i] - g[i + 600] > 0.5 {
            n += 1;
            i += 2_000;
        } else {
            i += 1;
        }
    }
    f64::from(n) * 48_000.0 / (g.len() - 2_000) as f64
}

fn hz(ty: u8, beats: Option<f32>, bpm: f32, secs: usize) -> f64 {
    let mut fx = pump(ty, beats, bpm);
    duck_hz(&gains(&mut fx, 48_000 * secs))
}

#[test]
fn at_126_bpm_a_quarter_note_pumps_at_2_1_hz_where_the_free_run_pumps_at_6_1_hz() {
    // Hardware A:25 Sidechain Whl II: 2.11 Hz at 126 BPM (`arm-tick-timers.md` s4); the free-run
    // render measured 6.11 Hz. Tolerance 0.1 Hz over 20 s (one duck = 0.05 Hz of resolution).
    let sync = hz(10, Some(1.0), 126.0, 20);
    assert!((sync - 2.10).abs() < 0.1, "sync {sync}");
    let free = hz(10, None, 126.0, 20);
    assert!((free - 6.108).abs() < 0.1, "free run {free}");
}

#[test]
fn the_divisions_scale_the_cycle_and_the_bpm_scales_with_them() {
    // 17 hardware divisions are `mod1_sync_beats` values 0.0625 .. 2 beats (`DELAY_SYNC_BEATS`).
    for beats in [0.5_f32, 0.25, 1.0, 1.5, 2.0] {
        let got = hz(10, Some(beats), 126.0, 20);
        let want = 126.0 / 60.0 / f64::from(beats);
        assert!(
            (got - want).abs() < want * 0.03 + 0.06,
            "beats {beats}: {got} vs {want}"
        );
    }
    let (slow, fast) = (hz(10, Some(1.0), 90.0, 20), hz(10, Some(1.0), 180.0, 20));
    assert!((fast / slow - 2.0).abs() < 0.1, "{slow} {fast}");
}

#[test]
fn both_pump_types_follow_the_clock_and_a_bpm_change_follows_at_once() {
    for ty in [10, 11] {
        let got = hz(ty, Some(1.0), 120.0, 20);
        assert!((got - 2.0).abs() < 0.1, "type {ty}: {got}");
    }
    let mut fx = pump(10, Some(1.0), 60.0);
    let a = duck_hz(&gains(&mut fx, 48_000 * 10));
    fx.clock_bpm = 240.0;
    let b = duck_hz(&gains(&mut fx, 48_000 * 10));
    assert!((a - 1.0).abs() < 0.15 && (b - 4.0).abs() < 0.3, "{a} {b}");
}

#[test]
fn free_run_is_unchanged_and_leaving_the_sync_returns_to_it() {
    let free = |f: &mut LayerFxChain| gains(f, 20_000);
    let mut a = pump(10, None, 126.0);
    let before = free(&mut a);
    // Same chain, sync switched on and off again for 1 s: the stage is rebuilt-free but must
    // return to the rate law of the knob (6.1 Hz).
    let mut b = pump(10, Some(1.0), 126.0);
    gains(&mut b, 48_000);
    b.mod1_sync_beats = None;
    let after = duck_hz(&gains(&mut b, 48_000 * 10));
    assert!((after - 6.108).abs() < 0.2, "{after}");
    // Free run is deterministic and identical to a chain that never saw a clock.
    let mut c = pump(10, None, 126.0);
    assert_eq!(before, free(&mut c));
    // The Master Clock value does not touch the free run.
    let mut d = pump(10, None, 33.0);
    assert_eq!(before, free(&mut d));
}

#[test]
fn only_pump_follows_the_clock_other_types_and_bad_clocks_stay_on_the_engine() {
    // RM in sync: engine path, no 2-frame latency.
    let mut rm = pump(5, Some(1.0), 126.0);
    rm.mod1_type = Mod1Type::RingMod;
    assert_ne!(gains(&mut rm, 16)[8], 0.0, "engine path has no latency");
    // PUMP with a zero or non-finite clock or division falls back to the engine pump.
    for (beats, bpm) in [(Some(0.0), 126.0), (Some(1.0), 0.0), (Some(1.0), f32::NAN)] {
        let mut fx = pump(10, beats, bpm);
        assert_ne!(gains(&mut fx, 16)[8], 0.0, "{beats:?} {bpm}");
    }
    // PUMP in sync is the firmware stage: 2 frames of latency.
    let mut fx = pump(10, Some(1.0), 126.0);
    let g = gains(&mut fx, 8);
    assert!(g[..2].iter().all(|x| *x == 0.0));
}

#[test]
fn a_type_change_or_a_pause_reuses_the_allocation_of_the_firmware_stage() {
    // Control thread: the program load allocates the stage; audio path: type changes and
    // sync / free-run switches re-initialise the same box (no `Box::new` while rendering).
    let mut fx = pump(10, Some(1.0), 126.0);
    fx.prepare_firmware_mod1();
    let at = |fx: &LayerFxChain| fx.fw_mod1_rest.as_deref().map(|b| b as *const _ as usize);
    let first = at(&fx);
    assert!(first.is_some());
    gains(&mut fx, 100);
    fx.mod1_type = Mod1Type::Wah;
    fx.mod1_type_raw = Some(8);
    gains(&mut fx, 100);
    fx.mod1_type = Mod1Type::Pump;
    fx.mod1_type_raw = Some(10);
    fx.mod1_sync_beats = None;
    gains(&mut fx, 100);
    fx.mod1_type = Mod1Type::AutoPan;
    fx.mod1_type_raw = Some(0);
    gains(&mut fx, 100); // parked, not freed
    fx.mod1_type = Mod1Type::Pump;
    fx.mod1_type_raw = Some(11);
    gains(&mut fx, 100);
    assert_eq!(at(&fx), first, "same allocation throughout");
    assert!(gains(&mut fx, 4_000).iter().any(|g| *g != 0.0));
}

#[test]
fn the_default_switches_run_the_firmware_pump_in_sync_and_legacy_pump_does_not() {
    // D134: `FirmwareFx::DEFAULT` has no `mod1`, only `pump`: PUMP in Master Clock sync is the
    // firmware stage (2 frames of latency, 2.1 Hz at 126 BPM); with `pump` off it is the engine
    // model (no latency) and the other types stay on the engine.
    let mut fx = pump(10, Some(1.0), 126.0);
    fx.firmware_fx = FirmwareFx::DEFAULT;
    let g = gains(&mut fx, 48_000 * 20);
    assert!(g[..2].iter().all(|x| *x == 0.0));
    assert!((duck_hz(&g) - 2.10).abs() < 0.1);
    let mut legacy = pump(10, Some(1.0), 126.0);
    legacy.firmware_fx = FirmwareFx {
        pump: false,
        ..FirmwareFx::DEFAULT
    };
    assert_ne!(gains(&mut legacy, 16)[8], 0.0);
    let mut other = pump(5, Some(1.0), 126.0);
    other.mod1_type = Mod1Type::RingMod;
    other.firmware_fx = FirmwareFx::DEFAULT;
    assert_ne!(
        gains(&mut other, 16)[8],
        0.0,
        "RM follows `mod1`, off by default"
    );
}

#[test]
fn the_duck_rate_is_bpm_over_60_per_division_at_the_four_check_tempos() {
    // D152: native duck rate for the tempos and divisions of docs/research/pump-dsp-source.md
    // s5. This pins the engine's own law (`N / 32` ducks per beat). The 32 beat span is VERIFIED
    // at the writer (D316); the default restarts the word at the sync switch, the chip never does.
    for bpm in [60.0_f32, 90.0, 126.0, 150.0] {
        for beats in [2.0_f32, 1.0, 0.5] {
            let got = hz(10, Some(beats), bpm, 8);
            let want = f64::from(bpm) / 60.0 / f64::from(beats);
            assert!(
                (got - want).abs() < want * 0.03 + 0.15,
                "{bpm} BPM, {beats} beats: {got} vs {want}"
            );
        }
    }
}

#[test]
fn the_first_duck_falls_on_the_clock_start() {
    // Clock word 0 at the start: the duck begins within the first beat's first 5 ms (latency of
    // 2 frames plus the ramp), not half a division later (the D134 counter model).
    let mut fx = pump(10, Some(1.0), 120.0);
    let g = gains(&mut fx, 48_000);
    let first_low = g.iter().position(|x| *x < 0.5).expect("a duck in 1 s");
    assert!(first_low < 240, "first duck at frame {first_low}");
}

// ---- opt-in `pump_clock_law` (D316): the PNO word lives in the chain, not in the stage ----

fn law_chain(ty: u8, beats: Option<f32>) -> LayerFxChain {
    let mut fx = pump(ty, beats, 120.0);
    fx.firmware_fx.pump_clock_law = true;
    fx
}

fn run(fx: &mut LayerFxChain, frames: usize) {
    for _ in 0..frames {
        fx.process_frame_with_bpm([1.0, 1.0], 120.0);
    }
}

/// Clock word as the stage sees it after `frames` more frames.
fn word(fx: &mut LayerFxChain) -> f64 {
    let st = fx.fw_mod1_rest.as_ref().expect("PUMP stage built");
    f64::from(st.clock_word()) / 4_294_967_296.0
}

/// 120 BPM, 48 kHz: one beat is 24,000 frames; the word is `beats / 32` of a wrap.
fn beats_of(w: f64) -> f64 {
    w * 32.0
}

#[test]
fn the_law_clock_does_not_restart_at_a_sync_switch() {
    let mut fx = law_chain(10, Some(1.0));
    run(&mut fx, 30_000);
    fx.mod1_sync_beats = None;
    run(&mut fx, 1_000);
    fx.mod1_sync_beats = Some(1.0);
    run(&mut fx, 8);
    let b = beats_of(word(&mut fx));
    assert!((b - 31_008.0 / 24_000.0).abs() < 0.01, "{b} beats");
    // The default model restarts the word at the switch.
    let mut d = pump(10, Some(1.0), 120.0);
    run(&mut d, 30_000);
    d.mod1_sync_beats = None;
    run(&mut d, 1_000);
    d.mod1_sync_beats = Some(1.0);
    run(&mut d, 8);
    assert!(beats_of(word(&mut d)) < 0.01);
}

#[test]
fn the_law_clock_runs_before_the_first_sync() {
    let mut fx = law_chain(10, None);
    run(&mut fx, 12_000);
    fx.mod1_sync_beats = Some(1.0);
    run(&mut fx, 8);
    let b = beats_of(word(&mut fx));
    assert!((b - 12_008.0 / 24_000.0).abs() < 0.01, "{b} beats");
}

#[test]
fn the_law_clock_keeps_running_with_mod1_off_and_across_a_pump_type_change() {
    let mut fx = law_chain(10, Some(1.0));
    run(&mut fx, 6_000);
    fx.mod1_type = Mod1Type::Off;
    run(&mut fx, 12_000);
    fx.mod1_type = Mod1Type::Pump;
    run(&mut fx, 6_000);
    fx.mod1_type_raw = Some(11); // PUMP 10 -> 11 rebuilds the stage
    run(&mut fx, 8);
    let b = beats_of(word(&mut fx));
    assert!((b - 24_008.0 / 24_000.0).abs() < 0.01, "{b} beats");
}

fn run_at(fx: &mut LayerFxChain, frames: usize, bpm: f32) {
    for _ in 0..frames {
        fx.process_frame_with_bpm([1.0, 1.0], bpm);
    }
}

/// VERIFIED: duck rate of the firmware PUMP in the SHARC oracle with the PNO word law at `N = 32`
/// (`python tools/fx_pump_clock_oracle.py`, 8 s of a steady sine, [pump-clock-oracle]
/// (`docs/research/pump-clock-oracle.md`)): 60 / 90 / 126 / 150 / 200 BPM give 0.9998 / 1.4999 /
/// 2.1000 / 2.5000 / 3.3333 Hz, the native law stage the same figures to 0.02 %. One duck per
/// beat at `N = 32`, so the clock word (`beats / 32` of a wrap) advances `bpm / 60` beats per second.
#[test]
fn the_law_clock_advances_bpm_over_sixty_beats_per_second_at_the_oracle_tempos() {
    for (bpm, oracle_hz) in [
        (60.0f32, 0.9998f64),
        (90.0, 1.4999),
        (126.0, 2.1),
        (150.0, 2.5),
        (200.0, 3.3333),
    ] {
        let mut fx = law_chain(10, Some(1.0));
        run_at(&mut fx, 4 * 48_000, bpm);
        let hz = beats_of(word(&mut fx)) / 4.0;
        assert!(
            (hz - oracle_hz).abs() < 5e-4 * oracle_hz,
            "{bpm} BPM: {hz} Hz"
        );
        assert!(
            (hz - f64::from(bpm) / 60.0).abs() < 1e-3,
            "{bpm} BPM: {hz} Hz"
        );
    }
}

/// A tempo edit while the chain runs changes only the slope of the word: the firmware sends the
/// new `R1` to the accumulator and never writes the position (`DM(0xB0164)`, D316), so there is
/// no jump or restart (1 beat at 120 BPM, then 1 beat at 60 BPM = 2 beats).
#[test]
fn a_tempo_edit_changes_the_slope_of_the_law_clock_and_does_not_jump_it() {
    let mut fx = law_chain(10, Some(1.0));
    run_at(&mut fx, 24_000, 120.0);
    let before = beats_of(word(&mut fx));
    assert!((before - 1.0).abs() < 0.01, "{before} beats");
    run_at(&mut fx, 8, 60.0); // the stage reads the word once per call (a few frames)
    let after = beats_of(word(&mut fx));
    assert!(
        after > before && after - before < 0.001,
        "no jump: {before} -> {after}"
    );
    run_at(&mut fx, 47_992, 60.0);
    let b = beats_of(word(&mut fx));
    assert!((b - 2.0).abs() < 0.01, "{b} beats");
}
