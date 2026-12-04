//! The host buffer of a golden run as a WAV file (`lle_golden --wav`), for listening and for
//! `tools/compare_core_lle.py`. Derived data: never committed (D20, D128).

use nord_sharc::runner::audio_bus::Stereo;
use std::path::{Path, PathBuf};

/// Host sample rate written to the WAV header: the DSP frame rate (43,402.34375 Hz, see
/// `nord_core::organ::FIRMWARE_FRAME_RATE_HZ`) rounded to a whole number; the 8 ppm error is
/// below anything a comparison resolves.
pub const WAV_RATE: u32 = 43_402;

/// Writes `host` as `DIR/<name>_<ticks>.wav` (creating `DIR`); returns the file path.
pub fn write_host_wav(
    dir: &Path,
    name: &str,
    ticks: u64,
    host: &Stereo,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let f = dir.join(format!("{name}_{ticks}.wav"));
    let bytes =
        nord_sharc::runner::audio::wav_bytes(&[host.left.clone(), host.right.clone()], WAV_RATE);
    std::fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_named_after_scenario_and_ticks_and_holds_both_channels() {
        let dir = std::env::temp_dir().join(format!("nord_lle_wavmod_{}", std::process::id()));
        let host = Stereo {
            left: vec![0.5, -0.5],
            right: vec![0.25, 0.0],
        };
        let f = write_host_wav(&dir, "x", 7, &host).unwrap();
        let b = std::fs::read(&f).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(f.ends_with("x_7.wav"));
        assert_eq!(b.len(), 44 + 2 * 2 * 4);
        assert_eq!(&b[44..48], &0.5f32.to_le_bytes());
        assert_eq!(&b[48..52], &0.25f32.to_le_bytes());
    }
}
