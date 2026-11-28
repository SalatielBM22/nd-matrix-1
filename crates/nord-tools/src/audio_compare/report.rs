//! The plain-data result of one comparison.

use super::envelope::Envelope;
use super::level::LevelStats;
use super::spectrum::SpectrumReport;
use super::verdict::Verdict;

/// How the two renders relate at the coarsest level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Same lag-0 frames, every sample bit-identical (includes two all-zero renders).
    Exact,
    /// Both renders are silent (at most [`super::signal::SILENCE_AMP`]) but not bit-identical.
    BothSilent,
    /// The reference sounds, the test is silent.
    GapTestSilent,
    /// The test sounds, the reference is silent.
    GapRefSilent,
    /// Both sound; the metrics carry the difference.
    Compared,
}

impl Status {
    /// Stable text form used in the JSON report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::BothSilent => "both_silent",
            Self::GapTestSilent => "gap_test_silent",
            Self::GapRefSilent => "gap_ref_silent",
            Self::Compared => "compared",
        }
    }

    /// True for the two one-sided silence cases.
    pub fn is_gap(self) -> bool {
        matches!(self, Self::GapTestSilent | Self::GapRefSilent)
    }
}

/// Frame bookkeeping (lengths, trims).
#[derive(Debug, Clone, PartialEq)]
pub struct Frames {
    /// Reference frames per channel.
    pub ref_frames: usize,
    /// Test frames per channel.
    pub test_frames: usize,
    /// Frames in the aligned common range every metric uses.
    pub compared: usize,
    /// Reference frames cut off (head by lag, tail by the shorter test).
    pub ref_trimmed: usize,
    /// Test frames cut off.
    pub test_trimmed: usize,
    /// `|test_frames - ref_frames|` in seconds.
    pub length_diff_s: f64,
}

/// Counters of the input hygiene pass, `[reference, test]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hygiene {
    /// NaN or infinite samples replaced by 0.
    pub nonfinite: [u64; 2],
    /// Denormal samples flushed to 0.
    pub denormals: [u64; 2],
    /// Samples at or above the clip level.
    pub clipped: [u64; 2],
}

/// Outcome of the lag search.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignInfo {
    /// Lag in frames (`test[i + lag]` matches `reference[i]`).
    pub lag: i64,
    /// Lag in milliseconds.
    pub lag_ms: f64,
    /// Normalised correlation at the lag.
    pub correlation: f64,
    /// The best lag sits on the search edge.
    pub at_search_edge: bool,
    /// Strongest other correlation peak over the chosen one (`0..=1`, information only).
    pub ambiguity: f64,
    /// Search half-width in frames.
    pub search_lag: usize,
}

/// Level difference and null of one channel (only when both renders have the same channel count
/// above one).
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelStats {
    /// RMS difference in dB.
    pub rms_diff_db: f64,
    /// Null depth in dB.
    pub null_db: f64,
}

/// Metrics of one note segment (or of the whole range when no note list was given).
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentReport {
    /// Row name.
    pub label: String,
    /// Start in seconds on the reference axis.
    pub start_s: f64,
    /// End in seconds on the reference axis.
    pub end_s: f64,
    /// Frames of the segment inside the compared range.
    pub frames: usize,
    /// Level and null of the segment.
    pub level: LevelStats,
    /// Envelope of the reference segment.
    pub ref_env: Envelope,
    /// Envelope of the test segment.
    pub test_env: Envelope,
    /// Exactly one side is silent in this segment.
    pub gap: bool,
    /// The segment was synthesised to cover the whole range (envelope checks only).
    pub implicit: bool,
}

/// Everything one comparison produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Name of the pair.
    pub label: String,
    /// Sample rate in Hz.
    pub rate: u32,
    /// Channels of the reference and of the test.
    pub channel_count: [usize; 2],
    /// Coarse relation of the two renders.
    pub status: Status,
    /// Lengths and trims.
    pub frames: Frames,
    /// Input hygiene counters.
    pub hygiene: Hygiene,
    /// Lag search outcome.
    pub alignment: AlignInfo,
    /// Level and null over the compared range (mono mix).
    pub level: LevelStats,
    /// Per-channel stats (empty unless both have the same channel count above one).
    pub channels: Vec<ChannelStats>,
    /// Band comparison.
    pub spectrum: SpectrumReport,
    /// Per-note (or whole-range) segments.
    pub segments: Vec<SegmentReport>,
    /// Pass/fail with every check.
    pub verdict: Verdict,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_names_are_stable_and_gaps_are_flagged() {
        let all = [
            (Status::Exact, "exact", false),
            (Status::BothSilent, "both_silent", false),
            (Status::GapTestSilent, "gap_test_silent", true),
            (Status::GapRefSilent, "gap_ref_silent", true),
            (Status::Compared, "compared", false),
        ];
        for (s, n, g) in all {
            assert_eq!((s.name(), s.is_gap()), (n, g));
        }
    }
}
