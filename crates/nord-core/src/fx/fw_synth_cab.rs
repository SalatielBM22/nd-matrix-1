//! The synth units' amp cabinet (`FirmwareFx::synth_cab`, opt-in).
//!
//! Routine `0x122B1D` filters each channel as
//!
//! ```text
//! y[n] = sum_k fir[k] x[n - k] + gain * cascade(x[n - delay])
//! ```
//!
//! with `cascade` twelve biquads in series, at `2F = 86,804.69 Hz`. The routine itself computes the
//! FIR in two halves (software, and the SHARC+ FIR0 accelerator for the older taps), which changes
//! nothing in the sum. VERIFIED against the `sharc-fx` oracle for the six amp types
//! (`tools/fx_synth_cabinet.py verify`, `docs/research/fx-synth-cabinet.md`).
//!
//! The engine runs its amp stage at `F`, so the `2F` response is band limited and decimated once,
//! when the update file is read, into an impulse response the existing convolver
//! ([`super::fw_cabinet`]) runs.

use super::fw_cabinet::LEN;
use super::fw_synth_cab_data::{self as data, CabWords};
use super::{DelayUnit, LayerFxChain};
use crate::dsp_image::cache::ImageCache;
use std::f64::consts::PI;
use std::path::Path;

/// One side of the half band interpolator, in frames at `2F`.
///
/// ASSUMED: an implementation choice, not a firmware value. With the real v1.66 words 16 errs by
/// up to 0.9 dB at 18 kHz and 64 is within 0.02 dB of 32. A trace of the firmware's own step from
/// `2F` to `F` would replace the filter.
const HALF: usize = 32;

/// The three responses at `F`, ready for the convolver.
#[derive(Debug, PartialEq)]
pub struct SynthCabs {
    /// Twin, JC, Small.
    ir: [[f32; LEN]; 3],
}

impl SynthCabs {
    /// The cabinets of the `bank0_CODE` image `code`.
    pub fn from_code(code: &[u8]) -> Result<Self, String> {
        let words = data::read(code, &data::RECORDS)?;
        Ok(Self::from_words(&words))
    }

    fn from_words(words: &[CabWords; 3]) -> Self {
        let h = half_band();
        Self {
            ir: std::array::from_fn(|k| decimate(&response(&words[k], 2 * LEN + HALF), &h)),
        }
    }

    /// The response of amp type `kind` (`kAmpTypeNew` 1..=6; pairs share a cabinet).
    pub(super) fn taps(&self, kind: u8) -> Option<&[f32; LEN]> {
        match kind {
            1..=6 => self.ir.get(usize::from(kind - 1) / 2),
            _ => None,
        }
    }
}

/// The first `n` samples of the cabinet's impulse response at `2F`.
fn response(w: &CabWords, n: usize) -> Vec<f64> {
    let mut v = vec![0.0f64; n];
    if let Some(x) = v.get_mut(w.delay) {
        *x = 1.0;
    }
    for &[b0, b1, a1, b2, a2] in &w.sections {
        let [b0, b1, a1, b2, a2] = [b0, b1, a1, b2, a2].map(f64::from);
        let (mut s1, mut s2) = (0.0, 0.0);
        for x in &mut v {
            let y = b0 * *x + s1;
            s1 = b1 * *x - a1 * y + s2;
            s2 = b2 * *x - a2 * y;
            *x = y;
        }
    }
    for (i, x) in v.iter_mut().enumerate() {
        *x = *x * f64::from(w.gain) + w.fir.get(i).copied().map_or(0.0, f64::from);
    }
    v
}

/// Blackman windowed half band low pass, `HALF` taps each side, unity gain at DC.
///
/// ASSUMED: the firmware's own step from `2F` back to `F` is not traced; an ideal band limit is
/// used. With `LEN` taps at `F` the result stays within 0.12 dB of the `2F` response up to 12 kHz
/// and 0.4 dB up to 18 kHz, the worst point a JC notch 62 dB under its peak
/// (`docs/research/fx-synth-cabinet.md` s4).
fn half_band() -> [f64; 2 * HALF + 1] {
    let mut h: [f64; 2 * HALF + 1] = std::array::from_fn(|i| {
        let k = i as f64 - HALF as f64;
        let sinc = if i == HALF {
            1.0
        } else {
            (PI * k / 2.0).sin() / (PI * k / 2.0)
        };
        let phase = PI * i as f64 / HALF as f64;
        0.5 * sinc * (0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos())
    });
    let sum: f64 = h.iter().sum();
    for x in &mut h {
        *x /= sum;
    }
    h
}

/// Every second sample of the band limited `2F` response, doubled so that the gain is unchanged.
fn decimate(h2: &[f64], h: &[f64; 2 * HALF + 1]) -> [f32; LEN] {
    std::array::from_fn(|m| {
        let sum: f64 = h
            .iter()
            .enumerate()
            .filter_map(|(i, c)| (2 * m + HALF).checked_sub(i).map(|n| (n, c)))
            .filter_map(|(n, c)| h2.get(n).map(|x| x * c))
            .sum();
        (2.0 * sum) as f32
    })
}

static CACHE: ImageCache<&'static SynthCabs> = ImageCache::new();

/// The cabinets of the OS update file `value` names (the `NS4_WAVE_TABLES` text); `Ok(None)` when
/// it names none. Setup time only: reads the file and allocates. Each file read stays in memory for
/// the life of the process (5 KB), so the audio path holds a plain reference.
pub(crate) fn load(value: Option<&str>) -> Result<Option<&'static SynthCabs>, String> {
    let cabs = CACHE.get(value, |path: &Path| {
        let code = crate::dsp_image::bank0_code(path)?;
        Ok(&*Box::leak(Box::new(SynthCabs::from_code(&code)?)))
    })?;
    Ok(cabs.map(|c| *c))
}

impl LayerFxChain {
    /// Hands the chain the cabinets of the user's update file. They are used by a synth chain while
    /// `firmware_fx.synth_cab` is on.
    pub(crate) fn set_synth_cabs(&mut self, cabs: &'static SynthCabs) {
        self.synth_cabs = Some(cabs);
    }

    /// The response the amp stage of this chain runs instead of the organ and piano one.
    pub(crate) fn synth_cab_taps(&self, kind: u8) -> Option<&'static [f32; LEN]> {
        if !self.firmware_fx.synth_cab || self.delay_unit != DelayUnit::Synth {
            return None;
        }
        self.synth_cabs.and_then(|c| c.taps(kind))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Cabinets made from the synthetic image of the data tests.
    pub(crate) fn synthetic_cabs() -> &'static SynthCabs {
        let (code, records) = data::tests::fixture();
        let words = data::read(&code, &records).unwrap();
        Box::leak(Box::new(SynthCabs::from_words(&words)))
    }

    fn gain_at(h: impl Iterator<Item = f64>, cycles_per_sample: f64) -> f64 {
        let (re, im) = h.enumerate().fold((0.0, 0.0), |(re, im), (n, x)| {
            let w = 2.0 * PI * cycles_per_sample * n as f64;
            (re + x * w.cos(), im - x * w.sin())
        });
        re.hypot(im)
    }

    #[test]
    fn the_response_is_the_fir_plus_the_delayed_cascade() {
        let mut sections = [[1.0, 0.0, 0.0, 0.0, 0.0]; data::SECTIONS];
        sections[3] = [2.0, 0.0, -0.5, 0.0, 0.0]; // y = 2 x + 0.5 y'
        let w = CabWords {
            fir: vec![1.0, 0.25],
            delay: 2,
            gain: 0.5,
            sections,
        };
        assert_eq!(response(&w, 5), [1.0, 0.25, 1.0, 0.5, 0.25]);
    }

    #[test]
    fn the_decimated_response_keeps_the_level_and_shape_at_the_same_frequencies() {
        let mut sections = [[1.0, 0.0, 0.0, 0.0, 0.0]; data::SECTIONS];
        sections[0] = [0.2, 0.2, -1.6, 0.0, 0.81]; // a resonance well below F / 2
        let w = CabWords {
            fir: vec![0.3, 0.2, 0.1],
            delay: 40,
            gain: 0.5,
            sections,
        };
        let h2 = response(&w, 2 * LEN + HALF);
        let hf = decimate(&h2, &half_band());
        for f in [0.001, 0.02, 0.05, 0.1, 0.2] {
            let want = gain_at(h2.iter().copied(), f / 2.0);
            let got = gain_at(hf.iter().map(|&x| f64::from(x)), f);
            assert!(
                (20.0 * (got / want).log10()).abs() < 0.3,
                "{f}: {got} {want}"
            );
        }
    }

    /// Needs the user's OS update file, like the other file-gated tests here: the real `2F`
    /// responses survive the step to `F` within 0.15 dB from 60 Hz to 12 kHz and 0.5 dB to 18 kHz.
    #[test]
    fn with_an_update_file_the_real_cabinets_keep_their_response_at_f() {
        let Ok(path) = std::env::var("NS4_WAVE_TABLES") else {
            return;
        };
        let code = crate::dsp_image::bank0_code(Path::new(&path)).unwrap();
        let words = data::read(&code, &data::RECORDS).unwrap();
        let cabs = SynthCabs::from_words(&words);
        let f = 43_402.343_75;
        for (k, w) in words.iter().enumerate() {
            let h2 = response(w, 8192);
            let mut hz = 60.0;
            while hz <= 18_000.0 {
                let want = gain_at(h2.iter().copied(), hz / (2.0 * f));
                let got = gain_at(cabs.ir[k].iter().map(|&x| f64::from(x)), hz / f);
                let db = 20.0 * (got / want).log10();
                let bound = if hz < 12_000.0 { 0.15 } else { 0.5 };
                assert!(db.abs() < bound, "cabinet {k} at {hz:.0} Hz: {db:.2} dB");
                hz *= 1.02;
            }
        }
    }

    #[test]
    fn types_pair_up_and_only_a_synth_chain_with_the_switch_uses_them() {
        let cabs = synthetic_cabs();
        assert_eq!(cabs.taps(1), cabs.taps(2));
        assert_ne!(cabs.taps(1), cabs.taps(3));
        assert!(cabs.taps(6).is_some() && cabs.taps(0).is_none() && cabs.taps(7).is_none());
        let mut fx = LayerFxChain::new(48_000.0);
        fx.delay_unit = DelayUnit::Synth;
        fx.firmware_fx.synth_cab = true;
        assert!(fx.synth_cab_taps(1).is_none(), "no file read yet");
        fx.set_synth_cabs(cabs);
        assert_eq!(fx.synth_cab_taps(1), cabs.taps(1));
        fx.firmware_fx.synth_cab = false;
        assert!(fx.synth_cab_taps(1).is_none());
        fx.firmware_fx.synth_cab = true;
        fx.delay_unit = DelayUnit::Piano;
        assert!(fx.synth_cab_taps(1).is_none());
    }

    #[test]
    fn the_amp_stage_switches_to_the_synth_cabinet_and_back() {
        let run = |fx: &mut LayerFxChain| -> Vec<[f32; 2]> {
            (0..256)
                .map(|n| {
                    let x = if n == 0 { 0.1 } else { 0.0 };
                    fx.process_amp_eq_comp(x, x, 1.0 / 48_000.0)
                })
                .collect()
        };
        let chain = |synth: bool| {
            let mut fx = LayerFxChain::new(48_000.0);
            fx.delay_unit = DelayUnit::Synth;
            fx.amp_cabinet = crate::fx::AmpCabinet::Twin;
            fx.firmware_fx.synth_cab = synth;
            fx.set_synth_cabs(synthetic_cabs());
            fx
        };
        let (mut off, mut on) = (chain(false), chain(true));
        let mut plain = LayerFxChain::new(48_000.0);
        plain.amp_cabinet = crate::fx::AmpCabinet::Twin;
        let reference = run(&mut plain);
        assert_eq!(run(&mut off), reference, "switch off: bit identical");
        assert_ne!(run(&mut on), reference);
        let synth = synthetic_cabs().taps(1).copied();
        let stage_runs_the_organ_cab = |fx: &LayerFxChain| {
            let stage = fx.fw_amp.as_ref().expect("the firmware amp stage runs");
            stage.matches(1, None)
        };
        assert!(synth.is_some() && !stage_runs_the_organ_cab(&on));
        on.firmware_fx.synth_cab = false;
        run(&mut on);
        assert!(
            stage_runs_the_organ_cab(&on),
            "the running stage was rebuilt"
        );
    }

    #[test]
    fn no_file_name_loads_nothing_and_a_bad_file_says_why() {
        assert_eq!(load(None), Ok(None));
        assert!(load(Some("no/such/update.exe")).is_err());
    }
}
