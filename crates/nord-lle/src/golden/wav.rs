//! The host buffer of a golden run as a WAV file (`lle_golden --wav`), for listening and for
//! `tools/compare_core_lle.py`. Derived data: never committed (D20, D128).

use nord_sharc::runner::audio_bus::{Frame, Stereo};
use std::path::{Path, PathBuf};

/// Host sample rate written to the WAV header: the DSP frame rate (43,402.34375 Hz, see
/// `nord_core::organ::FIRMWARE_FRAME_RATE_HZ`) rounded to a whole number; the 8 ppm error is
/// below anything a comparison resolves.
pub const WAV_RATE: u32 = 43_402;

/// Writes `left` and `right` to `dir/file` (creating `dir`); returns the file path.
fn write_pair(dir: &Path, file: &str, left: Vec<f32>, right: Vec<f32>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let f = dir.join(file);
    let bytes = nord_sharc::runner::audio::wav_bytes(&[left, right], WAV_RATE);
    std::fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))?;
    Ok(f)
}

/// Writes `host` as `DIR/<name>_<ticks>.wav` (creating `DIR`); returns the file path.
pub fn write_host_wav(
    dir: &Path,
    name: &str,
    ticks: u64,
    host: &Stereo,
) -> Result<PathBuf, String> {
    write_pair(
        dir,
        &format!("{name}_{ticks}.wav"),
        host.left.clone(),
        host.right.clone(),
    )
}

/// Writes the output `frames` of chip `chip` as `DIR/<name>_<ticks>_<chip>.wav`.
pub fn write_chip_wav(
    dir: &Path,
    name: &str,
    ticks: u64,
    chip: &str,
    frames: &[Frame],
) -> Result<PathBuf, String> {
    write_pair(
        dir,
        &format!("{name}_{ticks}_{chip}.wav"),
        frames.iter().map(|f| f[0]).collect(),
        frames.iter().map(|f| f[1]).collect(),
    )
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

    #[test]
    fn a_chip_file_carries_the_chip_name_and_its_frames() {
        let dir = std::env::temp_dir().join(format!("nord_lle_wavchip_{}", std::process::id()));
        let f = write_chip_wav(&dir, "x", 7, "pno1", &[[1.0, -1.0], [0.5, 0.5]]).unwrap();
        let b = std::fs::read(&f).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(f.ends_with("x_7_pno1.wav"));
        assert_eq!(&b[44..48], &1.0f32.to_le_bytes());
        assert_eq!(&b[48..52], &(-1.0f32).to_le_bytes());
    }
}
