//! Search settings and pass/fail thresholds with their documented defaults.
//!
//! Every numeric setting is addressable by name (`max-lag`, ...) from the command line
//! (`--max-lag 8`), a batch manifest (`"max-lag": 8`) or [`Config::set_number`]. Precedence in
//! batch mode: defaults, manifest `thresholds`, pair `thresholds`, command-line flags.

use super::spectrum::BandMode;
use serde_json::{Map, Value};

/// Pass/fail limits. All defaults are ASSUMED (no hardware evidence yet): they are a loose "same
/// sound" bar for two renders of one patch, meant to be tightened per use with the flags.
#[derive(Debug, Clone, PartialEq)]
pub struct Thresholds {
    /// Largest accepted `|lag|` in frames. ASSUMED: 32 frames (0.7 ms at 48 kHz), a latency that
    /// is inaudible as delay but already shifts phase; confirm against a known-good pair.
    pub max_lag: f64,
    /// Largest accepted length difference in seconds. ASSUMED: 0.1 s, a trimmed tail longer than
    /// this can hide audible decay.
    pub max_length_diff_s: f64,
    /// Largest accepted `|RMS difference|` in dB. ASSUMED: 1.0 dB, about the smallest level
    /// change heard on sustained notes.
    pub max_level_db: f64,
    /// Largest accepted `|peak difference|` in dB. ASSUMED: 2.0 dB, peaks of unrelated phase
    /// vary more than RMS.
    pub max_peak_db: f64,
    /// Null depth that must be reached or beaten, in dB. ASSUMED: -20 dB (residual at most 10 %
    /// of the reference RMS); -40 dB for a bit-near copy.
    pub max_null_db: f64,
    /// Largest accepted mean `|band difference|` in dB. ASSUMED: 2.0 dB.
    pub max_band_mean_db: f64,
    /// Largest accepted worst `|band difference|` in dB. ASSUMED: 6.0 dB.
    pub max_band_db: f64,
    /// Largest accepted `|attack time difference|` in ms. ASSUMED: 5 ms, about the smallest
    /// attack change heard on a plucked or struck sound.
    pub max_attack_ms: f64,
    /// Largest accepted relative T60 difference in percent. ASSUMED: 20 % (about 1.6 dB/s at a
    /// 60 dB/s decay).
    pub max_t60_pct: f64,
    /// Samples at full scale the test may have beyond the reference. ASSUMED: 0 (a clipping test
    /// render against a clean reference is a fault).
    pub max_extra_clips: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            max_lag: 32.0,
            max_length_diff_s: 0.1,
            max_level_db: 1.0,
            max_peak_db: 2.0,
            max_null_db: -20.0,
            max_band_mean_db: 2.0,
            max_band_db: 6.0,
            max_attack_ms: 5.0,
            max_t60_pct: 20.0,
            max_extra_clips: 0.0,
        }
    }
}

/// Alignment and spectrum settings plus the thresholds.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Largest lag searched in frames. ASSUMED: 2400 (50 ms at 48 kHz).
    pub search_lag: usize,
    /// Frames per signal used by the lag search. ASSUMED: 2^18 (5.5 s at 48 kHz), more than any
    /// single note, bounded so long renders stay fast.
    pub align_frames: usize,
    /// Band layout of the spectral comparison. ASSUMED: third octave (finest standard layout).
    pub bands: BandMode,
    /// Pass/fail limits.
    pub th: Thresholds,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            search_lag: 2_400,
            align_frames: 1 << 18,
            bands: BandMode::Third,
            th: Thresholds::default(),
        }
    }
}

/// Names of the numeric settings (flag names without the leading dashes).
pub const NUMERIC_KEYS: [&str; 12] = [
    "search-lag",
    "align-frames",
    "max-lag",
    "max-length-diff-s",
    "max-level-db",
    "max-peak-db",
    "max-null-db",
    "max-band-mean-db",
    "max-band-db",
    "max-attack-ms",
    "max-t60-pct",
    "max-extra-clips",
];

impl Config {
    /// Sets a numeric setting by name (`_` and `-` are interchangeable).
    pub fn set_number(&mut self, key: &str, v: f64) -> Result<(), String> {
        if !v.is_finite() {
            return Err(format!("{key}: value must be finite"));
        }
        let key = key.replace('_', "-");
        let positive = |name: &str| {
            if v >= 1.0 {
                Ok(v as usize)
            } else {
                Err(format!("{name}: value must be at least 1"))
            }
        };
        match key.as_str() {
            "search-lag" => self.search_lag = v.max(0.0) as usize,
            "align-frames" => self.align_frames = positive(&key)?,
            "max-lag" => self.th.max_lag = v,
            "max-length-diff-s" => self.th.max_length_diff_s = v,
            "max-level-db" => self.th.max_level_db = v,
            "max-peak-db" => self.th.max_peak_db = v,
            "max-null-db" => self.th.max_null_db = v,
            "max-band-mean-db" => self.th.max_band_mean_db = v,
            "max-band-db" => self.th.max_band_db = v,
            "max-attack-ms" => self.th.max_attack_ms = v,
            "max-t60-pct" => self.th.max_t60_pct = v,
            "max-extra-clips" => self.th.max_extra_clips = v,
            _ => return Err(format!("unknown setting {key:?}")),
        }
        Ok(())
    }

    /// Sets the text setting `bands` (`octave` or `third`).
    pub fn set_text(&mut self, key: &str, v: &str) -> Result<(), String> {
        match key {
            "bands" => {
                self.bands = BandMode::parse(v)
                    .ok_or_else(|| format!("bands: expected octave or third, got {v:?}"))?;
                Ok(())
            }
            _ => Err(format!("unknown setting {key:?}")),
        }
    }

    /// Applies a JSON object of settings (numbers, plus the string `bands`).
    pub fn apply_json(&mut self, obj: &Map<String, Value>) -> Result<(), String> {
        for (k, v) in obj {
            match v {
                Value::Number(n) => self.set_number(k, n.as_f64().unwrap_or(f64::NAN))?,
                Value::String(s) if k == "bands" => self.set_text(k, s)?,
                Value::String(_) => return Err(format!("{k}: expected a number")),
                _ => return Err(format!("{k}: expected a number or a string")),
            }
        }
        Ok(())
    }

    /// Applies one `key=value` pair as given on the command line.
    pub fn apply_text(&mut self, key: &str, value: &str) -> Result<(), String> {
        if key == "bands" {
            return self.set_text(key, value);
        }
        let v: f64 = value
            .parse()
            .map_err(|_| format!("--{key}: {value:?} is not a number"))?;
        self.set_number(key, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_documented_values() {
        let c = Config::default();
        assert_eq!(
            (c.search_lag, c.align_frames, c.bands),
            (2_400, 262_144, BandMode::Third)
        );
        let t = c.th;
        assert_eq!(
            (t.max_lag, t.max_length_diff_s, t.max_level_db),
            (32.0, 0.1, 1.0)
        );
        assert_eq!((t.max_peak_db, t.max_null_db), (2.0, -20.0));
        assert_eq!((t.max_band_mean_db, t.max_band_db), (2.0, 6.0));
        assert_eq!(
            (t.max_attack_ms, t.max_t60_pct, t.max_extra_clips),
            (5.0, 20.0, 0.0)
        );
    }

    #[test]
    fn every_numeric_key_is_settable_and_unknown_keys_are_rejected() {
        for k in NUMERIC_KEYS {
            let mut c = Config::default();
            c.set_number(k, 3.0).unwrap_or_else(|e| panic!("{k}: {e}"));
            assert_ne!(c, Config::default(), "{k} changed nothing");
        }
        let mut c = Config::default();
        assert!(c.set_number("nope", 1.0).is_err());
        assert!(c.set_number("max-lag", f64::NAN).is_err());
        assert!(c.set_number("align-frames", 0.0).is_err());
        c.set_number("max_null_db", -30.0).unwrap();
        assert_eq!(c.th.max_null_db, -30.0);
    }

    #[test]
    fn json_and_text_forms_agree() {
        let mut a = Config::default();
        let v: Value = serde_json::from_str(r#"{"max-lag": 4, "bands": "octave"}"#).unwrap();
        a.apply_json(v.as_object().unwrap()).unwrap();
        let mut b = Config::default();
        b.apply_text("max-lag", "4").unwrap();
        b.apply_text("bands", "octave").unwrap();
        assert_eq!(a, b);
        assert!(b.apply_text("max-lag", "x").is_err());
        assert!(b.apply_text("bands", "x").is_err());
        let text: Value = serde_json::from_str(r#"{"max-lag": "x"}"#).unwrap();
        assert_eq!(
            b.apply_json(text.as_object().unwrap()).unwrap_err(),
            "max-lag: expected a number"
        );
        let bad: Value = serde_json::from_str(r#"{"max-lag": [1]}"#).unwrap();
        assert!(b.apply_json(bad.as_object().unwrap()).is_err());
    }
}
