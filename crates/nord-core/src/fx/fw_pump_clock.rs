//! Master Clock input of the firmware PUMP (`kFx1Type` 10, 11, routine `0x122D2C`).
//!
//! **How the hardware follows the beat (ARM run + routine, D149).** The routine reads its LFO
//! position through the pointer `c[-29]`: `g = f(imul([c[-29]], c[-28]) + c[-18])`. Free run
//! points `c[-29]` at its own phase word `c[-31]` with `c[-28] = 1`. With `kFx1ClkEnable` = 1 the
//! ARM handler of `kFx1RateClkDiv` rewrites **both**: `c[-29]` becomes the address `0xC0C70` (a
//! word of the FX core 1 pass, copied every pass from `DM(0xC0230)`, a word of the FX receive
//! DMA strip) and `c[-28]` becomes `N(v)`. The own phase, its increment `c[-32]` and the
//! counter `c[-0x15]` then no longer reach the output: the gain is a function of the clock word
//! times `N`, so the duck repeats `N` times per wrap of the clock word. The word is filled on the
//! DSP side (DMA), not by an ARM message: the ARM never writes it (boot log, harness).
//!
//! VERIFIED: pointer, `N` and the unchanged `c[-18]`, `c[-22]` under MST CLK = ARM run
//! (`docs/research/fx-mod-types.md` s7.2, `tools/fx_pump_clock_probe.py`, output `docs/research/data/fx-pump-clock-probe.txt`); `c[-29]` is the only
//! read of the position (the oracle verified port `fw_pump`, 500/500).
//!
//! **Who writes the word (D316, OQ36, `docs/research/pump-clock-writer.md`).** The ARM store
//! `0xC023D7B4` sends `R1 = round(bpm * 2^40 / (960 F))` to PNO core 1 `DM(0xB016E)` (`F` =
//! 43,402.34375 Hz); the PNO routine at pc `0x242368` adds `R1 * DM(0xB0170) = R1 * 2^23`
//! (fractional MAC, `MRF += R1 * R2`, low part dropped: `R1 >> 8`) to the word every pass (`F / 2` passes per second)
//! and keeps the word in `DM(0xB0164)` (copies in `DM(0xB016C)` and `DM(0xB03F9)`). The ARM reads
//! that word (`>> 8`, 24 bit) as the Master Clock position (`0xC023DE74`, DSP address table
//! `0xC0549DE8`: `0xB0164`, `0xB0166`, `0xB0168`, `0xB016A`). The word therefore advances
//! `bpm / 60 / 32` of a wrap per second: **one wrap per 32 beats** at every tempo, and no ARM write
//! ever resets it (96,111 boot messages and 1,500 ticks of A:25: no store to `0xB0164..0xB016D`).
//! VERIFIED: `R1` at five tempos (30, 90, 120, 126, 200 BPM) = ARM harness,
//! `docs/research/data/pump-clock-arm-words.csv`, checked by [`arm_increment`] and the test
//! `the_arm_word_follows_the_law_at_five_tempos`; the routine step `R1 >> 8` per pass = LLE run of
//! the PNO core 1 image (`sharc-live`, 12,988 per pass at 126 BPM, `tools/arm_pump_clock.py live`).
//! VERIFIED (D353, `docs/research/oq36-pno-fx-transfer.md`): this word is the one the FX core
//! copies from `DM(0xC0230)` (PNO core 1 to PNO core 2 transmit buffer to the FX receive DMA, DMA
//! descriptors and live ping-pong); A:25 `N` = 32 gives 2.10 Hz at 126 BPM against the 2.098 Hz of
//! the one hardware clip. VERIFIED (D366, `tools/fx_pump_clock_oracle.py`): the duck rate of the
//! routine in the FX chip oracle equals `bpm / 60 * N / 32` within 0.02 % at five tempos.
//! Zero point: the accumulator starts at 0 with the DSP and is
//! never reset, so the duck phase is the beats since the DSP start, not since the clock start
//! (the opt-in `FirmwareFx::pump_clock_law` follows this; the default restarts the word at the
//! sync switch, ASSUMED duck on the beat).

use super::fw_chorus::CTX_I1;
use crate::organ::FIRMWARE_FRAME_RATE_HZ;

/// Spare context word `c[0x2A]` that holds the engine's clock word; `c[-29]` points at it under
/// the Master Clock (the hardware points at `0xC0C70`).
pub(super) const CLOCK_WORD: i32 = 0x2A;

/// Address of [`CLOCK_WORD`] in the context of the port (the value of `c[-29]` under sync).
pub(super) const CLOCK_ADDRESS: u32 = CTX_I1 + CLOCK_WORD as u32;

/// Span of the clock word in beats (one wrap of 2^32). VERIFIED by the ARM word law
/// ([`arm_increment`]) and the PNO routine, see the module note.
const SPAN_BEATS: f32 = 32.0;

/// ARM word `R1` for `DM(0xB016E)` of PNO core 1 at `bpm`: `round(bpm * 2^40 / (960 F))`, 26,388.54
/// per BPM. VERIFIED: 5 of 5 captured tempos exact
/// (`docs/research/data/pump-clock-arm-words.csv`, test `the_arm_word_follows_the_law_at_five_tempos`).
/// A bad tempo gives 0 (the word holds).
pub fn arm_increment(bpm: f64) -> u32 {
    if !(bpm.is_finite() && bpm > 0.0) {
        return 0;
    }
    (bpm * 1_099_511_627_776.0 / (960.0 * FIRMWARE_FRAME_RATE_HZ))
        .round()
        .min(f64::from(u32::MAX)) as u32
}

/// The PNO core 1 clock word (`0x242368`): `word += R1 >> 8` (wrapping, 32 bit) per DSP pass. The
/// routine adds the fractional product `R1 * 0x800000` to `{word, R4}` but `R4` is not kept, so the
/// low part is dropped every pass (floor, no carry). Starts at 0 and is never reset.
/// VERIFIED against the LLE run of the PNO core 1 image: step per pass 12,988 at `0x32BC1C`
/// (`R1 / 256` = 12,988.1), 12,369 at `0x3051A1` (12,369.6: floor, not round), 20,616 at
/// `0x50880D`, 3,092 at `0xC1468`, and 0, 0, 0, 1, 1, 1, 1, 2 at `0x7F, 0x80, 0x81, 0x17F, 0x180,
/// 0x181, 0x1FF, 0x200` (`tools/arm_pump_clock.py live`, test `the_word_steps_r1_shr_8_per_pass`).
/// The pass cadence `F / 2` is the DSP frame rate over two frames per call
/// (`docs/research/dsp-frame-rate.md`, `fx-leslie.md` s7).
#[derive(Debug, Clone, Default)]
pub(super) struct FwClock {
    word: u32,
    passes: f64,
}

impl FwClock {
    /// Advances by `frames` engine frames at `fs` with the ARM word `r1` and returns the word
    /// before the step.
    pub(super) fn advance(&mut self, frames: f64, fs: f64, r1: u32) -> u32 {
        let word = self.word;
        if fs.is_finite() && fs > 0.0 {
            self.passes += frames * (FIRMWARE_FRAME_RATE_HZ / 2.0) / fs;
        }
        while self.passes >= 1.0 {
            self.word = self.word.wrapping_add(r1 >> 8);
            self.passes -= 1.0;
        }
        word
    }
}

/// Phase multiplier `N` for a division of `beats`: `32 / beats` rounded, at least 1. Equals the
/// ARM's `N(v)` for the stored rates (`sync_beats(v) = 32 / N`).
pub(super) fn multiplier(beats: f32) -> u32 {
    if beats.is_finite() && beats > 0.0 {
        (SPAN_BEATS / beats).round().clamp(1.0, 4096.0) as u32
    } else {
        1
    }
}

/// Clock word generator: a 32 bit saw that wraps once every `span` engine frames.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ClockWord {
    frac: f64,
}

impl ClockWord {
    /// Restarts at word 0 (the clock start).
    pub(super) fn restart(&mut self) {
        self.frac = 0.0;
    }

    /// Advances by `frames` engine frames over a wrap of `span` frames and returns the word
    /// before the step. A bad span holds the word.
    pub(super) fn advance(&mut self, frames: f64, span: f64) -> u32 {
        let word = (self.frac * 4_294_967_296.0) as u32;
        if span.is_finite() && span > 0.0 {
            self.frac = (self.frac + frames / span).fract();
        }
        word
    }
}

/// First rate value `v` (7 bit `kFx1RateClkDiv`) of each of the 15 steps of the PUMP phase
/// multiplier `c[-28]` the ARM writes under MST CLK, and that multiplier `N`.
///
/// VERIFIED: harness run (`tools/fx_clients.py` unit 0, type 10, `kFx1ClkEnable` 1, `kFx1RateClkDiv`
/// 0..=127, word `c[-28]`, `docs/research/data/fx-pump-sync-n.csv`): 128 of 128 values; without sync
/// `c[-28]` is 1. The clock word wraps once per 32 beats (VERIFIED at the writer, see the module
/// docs; VERIFIED that the FX core reads that word, D353), so `N / 32` ducks per beat; it reproduces the one hardware clip (A:25 rate 73: `N` = 32, one beat, 2.11 Hz
/// measured at 126 BPM, EMPIRICAL).
const SYNC_STEPS: [(u32, f32); 15] = [
    (0, 2.0),
    (9, 3.0),
    (18, 4.0),
    (26, 6.0),
    (35, 8.0),
    (43, 12.0),
    (52, 16.0),
    (60, 24.0),
    (69, 32.0),
    (77, 48.0),
    (86, 64.0),
    (94, 96.0),
    (103, 128.0),
    (111, 192.0),
    (120, 256.0),
];

/// Beats per PUMP cycle under MST CLK for the stored 7 bit rate `v`: `32 / N(v)`.
pub(crate) fn sync_beats(v: u32) -> f32 {
    let n = SYNC_STEPS
        .iter()
        .rev()
        .find(|(from, _)| v >= *from)
        .map_or(2.0, |s| s.1);
    32.0 / n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_word_wraps_once_per_span_and_restarts_at_zero() {
        let mut c = ClockWord::default();
        assert_eq!(c.advance(2.0, 1000.0), 0);
        let mut last = 0;
        let mut wraps = 0;
        for _ in 0..999 {
            let w = c.advance(2.0, 1000.0);
            if w < last {
                wraps += 1;
            }
            last = w;
        }
        assert_eq!(wraps, 1, "2000 frames over a 1000 frame span");
        assert!((f64::from(last) / 4_294_967_296.0 - 0.998).abs() < 1.0e-3);
        c.restart();
        assert_eq!(c.advance(2.0, 1000.0), 0);
        let held = c.advance(2.0, 0.0);
        assert_eq!(c.advance(2.0, f64::NAN), held, "a bad span holds the word");
    }

    #[test]
    fn the_arm_word_follows_the_law_at_five_tempos() {
        let csv = include_str!("../../../../docs/research/data/pump-clock-arm-words.csv");
        let mut n = 0;
        for line in csv.lines().skip(1) {
            let mut f = line.split(',');
            let bpm: f64 = f.next().unwrap().parse().unwrap();
            let word = u32::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16).unwrap();
            assert_eq!(arm_increment(bpm), word, "{bpm} BPM");
            n += 1;
        }
        assert_eq!(n, 5);
        assert_eq!(arm_increment(0.0), 0);
        assert_eq!(arm_increment(f64::NAN), 0);
        assert_eq!(arm_increment(-5.0), 0);
    }

    #[test]
    fn the_word_steps_r1_shr_8_per_pass() {
        // LLE run of PNO core 1 at R1 = 0x32BC1C: 10 passes gave 0x1FB58 = 129,880 in the word and
        // 100 more passes 1,298,800 (exactly 12,988 each: no carry of the 0.109 fraction).
        let mut c = FwClock::default();
        let fs = FIRMWARE_FRAME_RATE_HZ; // one engine frame per DSP frame: two frames per pass
        let mut word = 0;
        for _ in 0..11 {
            word = c.advance(2.0, fs, 0x0032_BC1C);
        }
        assert_eq!(
            word, 0x1_FB58,
            "word read at the 11th call = after 10 passes"
        );
        let mut after = 0;
        for _ in 0..100 {
            after = c.advance(2.0, fs, 0x0032_BC1C);
        }
        assert_eq!(after - word, 1_298_800, "100 passes between the two reads");
        // Floor at the low ARM words (LLE steps 0, 0, 0, 1, 1, 1, 1, 2 per pass).
        for (r1, step) in [
            (0x7F, 0),
            (0x80, 0),
            (0x81, 0),
            (0x17F, 1),
            (0x180, 1),
            (0x1FF, 1),
            (0x200, 2),
        ] {
            let mut c = FwClock::default();
            c.advance(2.0, fs, r1);
            assert_eq!(c.advance(2.0, fs, r1), step, "R1 {r1:#x}");
        }
        // Floor, not round: 0x3051A1 / 256 = 12,369.63 steps 12,369.
        let mut c = FwClock::default();
        c.advance(2.0, fs, 0x0030_51A1);
        assert_eq!(c.advance(2.0, fs, 0x0030_51A1), 12_369);
    }

    #[test]
    fn one_wrap_is_32_beats_at_every_tempo() {
        // The word wraps after 2^32 / (R1 >> 8) passes of F / 2 per second (the floor of the step
        // costs up to 0.03 % of the span at 30 BPM: the firmware's own tempo error).
        for bpm in [30.0, 90.0, 120.0, 126.0, 200.0] {
            let step = f64::from(arm_increment(bpm) >> 8);
            let seconds = 4_294_967_296.0 / step / (FIRMWARE_FRAME_RATE_HZ / 2.0);
            let beats = seconds * bpm / 60.0;
            assert!(
                (beats - 32.0).abs() < 32.0 * 4.0e-4,
                "{bpm} BPM: {beats} beats"
            );
        }
    }

    #[test]
    fn the_firmware_clock_free_runs_from_zero_and_ignores_a_tempo_change() {
        let mut c = FwClock::default();
        assert_eq!(
            c.advance(2.0, 48_000.0, arm_increment(120.0)),
            0,
            "starts at 0"
        );
        let r1 = arm_increment(120.0);
        let mut last = 0;
        for _ in 0..1000 {
            last = c.advance(2.0, 48_000.0, r1);
        }
        let before = last;
        // A tempo change keeps the position and changes only the slope.
        let after = c.advance(2.0, 48_000.0, arm_increment(60.0));
        assert!(after >= before, "no reset");
        let d1 = c
            .advance(2.0, 48_000.0, arm_increment(60.0))
            .wrapping_sub(after);
        assert!(
            d1 > 0 && d1 < (before / 900),
            "slope halves, position continues"
        );
    }

    #[test]
    fn the_multiplier_is_the_arm_n_for_the_stored_rates() {
        assert_eq!(multiplier(1.0), 32);
        assert_eq!(multiplier(0.125), 256);
        assert_eq!(multiplier(16.0), 2);
        assert_eq!(multiplier(0.0), 1);
        assert_eq!(multiplier(f32::NAN), 1);
        for v in 0..128 {
            assert_eq!(
                multiplier(sync_beats(v)) as f32,
                32.0 / sync_beats(v),
                "v {v}"
            );
        }
    }

    #[test]
    fn the_sync_law_matches_the_captured_steps() {
        assert_eq!(sync_beats(73), 1.0, "A:25: one duck per beat");
        assert_eq!(sync_beats(0), 16.0);
        assert_eq!(sync_beats(8), 16.0);
        assert_eq!(sync_beats(9), 32.0 / 3.0);
        assert_eq!(sync_beats(68), 32.0 / 24.0);
        assert_eq!(sync_beats(127), 0.125);
        let csv = include_str!("../../../../docs/research/data/fx-pump-sync-n.csv");
        for line in csv.lines().skip(1) {
            let (v, n) = line.split_once(',').unwrap();
            let (v, n): (u32, f32) = (v.parse().unwrap(), n.parse().unwrap());
            assert_eq!(sync_beats(v), 32.0 / n, "v {v}");
        }
    }
}
