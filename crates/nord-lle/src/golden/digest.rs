//! [`StreamDigest`]: the digest of one stereo stream (a chip output, or the host buffer).
//!
//! FNV-1a 64 over the little-endian bytes of every sample bit pattern (`-0.0` differs from `0.0`,
//! two NaN payloads differ), plus the facts a reader needs next to the hash: frames, non-finite
//! count, peak of the finite samples and the first frame with a non-zero sample. No wall time, no
//! thread id and no host-dependent value enters it. The text form is the line of the pin file
//! (`pin.rs`).

use nord_sharc::runner::audio_bus::Frame;

const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// What one stream looked like, hash first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamDigest {
    /// FNV-1a 64 over the sample bits, left then right per frame.
    pub hash: u64,
    pub frames: u64,
    /// NaN or infinite samples (not in `peak`).
    pub non_finite: u64,
    /// Largest absolute finite sample.
    pub peak: f32,
    /// Index of the first frame with a non-zero sample.
    pub first_nonzero: Option<u64>,
}

impl Default for StreamDigest {
    fn default() -> Self {
        Self {
            hash: BASIS,
            frames: 0,
            non_finite: 0,
            peak: 0.0,
            first_nonzero: None,
        }
    }
}

impl StreamDigest {
    /// Folds `frames` into the digest.
    pub fn add(&mut self, frames: &[Frame]) {
        for f in frames {
            for x in f {
                for b in x.to_bits().to_le_bytes() {
                    self.hash = (self.hash ^ u64::from(b)).wrapping_mul(PRIME);
                }
                if !x.is_finite() {
                    self.non_finite += 1;
                } else {
                    self.peak = self.peak.max(x.abs());
                }
                if *x != 0.0 && self.first_nonzero.is_none() {
                    self.first_nonzero = Some(self.frames);
                }
            }
            self.frames += 1;
        }
    }

    /// The digest of `left` and `right` taken as one stream (the host buffer).
    pub fn of_stereo(left: &[f32], right: &[f32]) -> Self {
        let mut d = Self::default();
        for (l, r) in left.iter().zip(right) {
            d.add(&[[*l, *r]]);
        }
        d
    }

    /// `true` when every sample is finite.
    pub fn finite(&self) -> bool {
        self.non_finite == 0
    }

    /// `true` when no sample was non-zero (an idle chip, or one the firmware has not driven).
    pub fn silent(&self) -> bool {
        self.first_nonzero.is_none()
    }

    /// `hash=<16 hex> frames=N nonfinite=N peak=<8 hex bits> first=<N|->`.
    pub fn text(&self) -> String {
        let first = self
            .first_nonzero
            .map_or("-".to_string(), |f| f.to_string());
        format!(
            "hash={:016x} frames={} nonfinite={} peak={:08x} first={first}",
            self.hash,
            self.frames,
            self.non_finite,
            self.peak.to_bits()
        )
    }

    /// Parses [`StreamDigest::text`].
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut d = Self::default();
        let mut seen = 0u8;
        for tok in s.split_whitespace() {
            let (k, v) = tok.split_once('=').ok_or(format!("bad token {tok:?}"))?;
            let num = |r: u32| u64::from_str_radix(v, r).map_err(|e| format!("{tok}: {e}"));
            match k {
                "hash" => d.hash = num(16)?,
                "frames" => d.frames = num(10)?,
                "nonfinite" => d.non_finite = num(10)?,
                "peak" => d.peak = f32::from_bits(num(16)? as u32),
                "first" => d.first_nonzero = if v == "-" { None } else { Some(num(10)?) },
                _ => return Err(format!("unknown key {k:?}")),
            }
            seen += 1;
        }
        if seen != 5 {
            return Err(format!("expected 5 fields, got {seen}: {s:?}"));
        }
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_bit_changes_the_hash_and_order_matters() {
        let mut a = StreamDigest::default();
        a.add(&[[1.0, 2.0], [3.0, 4.0]]);
        let h = |f: &[Frame]| {
            let mut d = StreamDigest::default();
            d.add(f);
            d.hash
        };
        assert_eq!(a.hash, h(&[[1.0, 2.0], [3.0, 4.0]]));
        assert_ne!(a.hash, h(&[[1.0, 2.0], [3.0, 4.5]]));
        assert_ne!(a.hash, h(&[[3.0, 4.0], [1.0, 2.0]]));
        assert_ne!(
            h(&[[0.0, 0.0]]),
            h(&[[-0.0, 0.0]]),
            "-0.0 is another bit pattern"
        );
        // splitting the stream into passes does not change the digest
        let mut b = StreamDigest::default();
        b.add(&[[1.0, 2.0]]);
        b.add(&[[3.0, 4.0]]);
        assert_eq!(a, b);
    }

    #[test]
    fn the_facts_next_to_the_hash_are_right() {
        let mut d = StreamDigest::default();
        d.add(&[[0.0, 0.0], [0.0, -0.5], [f32::NAN, 0.25]]);
        assert_eq!((d.frames, d.non_finite, d.peak), (3, 1, 0.5));
        assert_eq!(d.first_nonzero, Some(1));
        assert!(!d.finite() && !d.silent());
        let mut s = StreamDigest::default();
        s.add(&[[0.0; 2]; 4]);
        assert!(s.silent() && s.finite());
        assert_eq!(StreamDigest::of_stereo(&[1.0, 2.0], &[3.0, 4.0]).hash, {
            let mut d = StreamDigest::default();
            d.add(&[[1.0, 3.0], [2.0, 4.0]]);
            d.hash
        });
    }

    #[test]
    fn the_text_form_round_trips_and_bad_text_is_an_error() {
        let mut d = StreamDigest::default();
        d.add(&[[0.0, 0.0], [0.125, -0.75]]);
        assert_eq!(StreamDigest::parse(&d.text()), Ok(d));
        let silent = StreamDigest::default();
        assert_eq!(StreamDigest::parse(&silent.text()), Ok(silent));
        assert!(StreamDigest::parse("hash=zz frames=1 nonfinite=0 peak=0 first=-").is_err());
        assert!(StreamDigest::parse("hash=00 frames=1").is_err());
        assert!(StreamDigest::parse("colour=red").is_err());
        assert!(StreamDigest::parse("hash").is_err());
    }
}
