//! Decoded PCM feed of the SY source ring (the unpacker bypassed): the library form of the
//! `pcm` command of `sharc-ref` (`src/bin/sharc_ref/pcm_ring.rs`, D150, D154), for the live SY
//! model. It keeps the 128 frame source ring of one voice filled ahead of the resampler read
//! position with consecutive stereo frames and adds the frames written to the unpacker credit word,
//! so the voice never calls the unpacker (and its ring is not overwritten).
//!
//! Provenance (the numbers are those of `pcm_ring.rs`):
//! - Ring base `DM(rec + 0x31)`, 128 frames, interleaved left / right words: `VERIFIED`
//!   (`sy-smp-audio.md` s3).
//! - Read position `DM(rec + 0x2B) >> 25` is the ring frame index: `VERIFIED` for the initial
//!   value (frame 125), `EMPIRICAL` that it advances with the resampler read index.
//! - Keeping 96 frames written ahead: `EMPIRICAL` (D154, `sample-gaps.md`).
//! - The credit word `rec + 0x10` takes the frames written (listing `0x20A5`): `VERIFIED`; the
//!   firmware subtracts 128 per ring pass: `EMPIRICAL` (D154).

use crate::core::Core;

use super::live_sy::{REC_BASE, REC_STRIDE};

/// Ring frames of the SY source ring.
pub const RING_FRAMES: i64 = 128;
/// Default frames kept written ahead of the read position.
pub const DEFAULT_AHEAD: i64 = 96;
const RING_BASE_FIELD: u32 = 0x31;
const PHASE_FIELD: u32 = 0x2B;
const CREDIT_FIELD: u32 = 0x10;

/// Per-voice feed state.
#[derive(Debug, Clone)]
pub struct PcmFeed {
    pub voice: u32,
    /// Interleaved left / right frames (`2 * frames` values), ring scaled.
    pub samples: Vec<f32>,
    /// Source frames written so far.
    pub written: i64,
    /// Unwrapped read position in source frames.
    pub pos: i64,
    last_idx: Option<i64>,
    pub ahead: i64,
}

impl PcmFeed {
    pub fn new(voice: u32, samples: Vec<f32>) -> Self {
        Self {
            voice,
            samples,
            written: 0,
            pos: 0,
            last_idx: None,
            ahead: DEFAULT_AHEAD,
        }
    }

    /// Advances the read position to ring frame `idx`; the source frames to write now.
    fn advance(&mut self, idx: i64) -> std::ops::Range<i64> {
        match self.last_idx {
            None => self.pos = idx - RING_FRAMES,
            Some(last) => self.pos += (idx - last).rem_euclid(RING_FRAMES),
        }
        self.last_idx = Some(idx);
        let from = self.written;
        let target = (self.pos + self.ahead).max(from);
        self.written = target;
        from..target
    }

    /// Left and right value of source frame `n` (zeros outside the data).
    fn frame(&self, n: i64) -> (f32, f32) {
        let at = usize::try_from(n).ok().map(|n| 2 * n);
        at.and_then(|a| Some((*self.samples.get(a)?, *self.samples.get(a + 1)?)))
            .unwrap_or((0.0, 0.0))
    }

    /// Writes the next frames into the ring before an audio interrupt. A voice without a ring
    /// base yet (before its prepare state) is skipped.
    pub fn apply(&mut self, core: &mut Core) -> Result<(), String> {
        let bad = |a: u32| format!("pcm feed: bad address {a:#x}");
        let rec = REC_BASE + REC_STRIDE * self.voice;
        let base = core.dm_read(rec + RING_BASE_FIELD).map_err(bad)?;
        if base == 0 {
            return Ok(());
        }
        let idx = i64::from(core.dm_read(rec + PHASE_FIELD).map_err(bad)? >> 25);
        let new = self.advance(idx);
        let credit = new.end - new.start;
        for n in new {
            let (l, r) = self.frame(n);
            let slot = base + 2 * (n.rem_euclid(RING_FRAMES) as u32);
            core.dm_write(slot, l.to_bits()).map_err(bad)?;
            core.dm_write(slot + 1, r.to_bits()).map_err(bad)?;
        }
        if credit > 0 {
            let word = core.dm_read(rec + CREDIT_FIELD).map_err(bad)?;
            core.dm_write(
                rec + CREDIT_FIELD,
                (word as i32).wrapping_add(credit as i32) as u32,
            )
            .map_err(bad)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_tracks_wrap_and_writes_ahead_once() {
        let mut f = PcmFeed::new(0, vec![0.0; 1000]);
        assert_eq!(f.advance(125), 0..93);
        assert_eq!(f.advance(127), 93..95);
        assert_eq!(f.advance(1), 95..97);
        assert_eq!(f.pos, 1);
        assert_eq!(f.advance(1), 97..97);
    }

    #[test]
    fn frames_outside_the_data_are_zero() {
        let f = PcmFeed::new(0, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(f.frame(1), (3.0, 4.0));
        assert_eq!(f.frame(2), (0.0, 0.0));
        assert_eq!(f.frame(-1), (0.0, 0.0));
    }
}
