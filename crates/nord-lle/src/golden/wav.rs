//! The host buffer of a golden run as a WAV file (`lle_golden --wav`), for listening and for
//! `tools/compare_core_lle.py`. Derived data: never committed (D20, D128).

use super::tap::Post;
use nord_sharc::runner::audio_bus::{Frame, Stereo};
use std::fmt::Write as _;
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

/// Text of the ARM messages a chip accepted: `pass dm_addr word2_hex value` per line, with
/// `dm_addr` the DM word index the engine posted (`word1` below `0x100000`), or
/// (`word1` - 0x2800_0000) / 4 for a system byte address of the core 1 window (other `word1`
/// values are printed as `word1=0x...`). Read with a spreadsheet or `tools/compare_core_lle.py` friends.
pub fn posts_text(posts: &[Post]) -> String {
    let mut s = String::from(
        "pass dm_addr word2 value
",
    );
    for p in posts {
        // `Tap::post` records DM word indices (the engine has already resolved the byte address);
        // a system byte address of the core 1 window is still read as before
        let a = match p.word1.checked_sub(0x2800_0000) {
            _ if p.word1 < 0x0010_0000 => format!("0x{:X}", p.word1),
            Some(d) if d % 4 == 0 && d < 0x0100_0000 => format!("0x{:X}", d / 4),
            _ => format!("word1=0x{:08X}", p.word1),
        };
        let _ = writeln!(
            s,
            "{} {a} {:08X} {:e}",
            p.pass,
            p.word2,
            f32::from_bits(p.word2)
        );
    }
    s
}

/// Writes [`posts_text`] as `DIR/<name>_<ticks>_<chip>_posts.txt`; returns the path.
pub fn write_chip_posts(
    dir: &Path,
    name: &str,
    ticks: u64,
    chip: &str,
    posts: &[Post],
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let f = dir.join(format!("{name}_{ticks}_{chip}_posts.txt"));
    std::fs::write(&f, posts_text(posts)).map_err(|e| format!("{}: {e}", f.display()))?;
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

    #[test]
    fn posts_are_listed_with_the_data_word_address_and_the_float_value() {
        let t = posts_text(&[
            Post {
                pass: 3,
                word1: 0x2800_0000 + 4 * 0x95122,
                word2: 0.5f32.to_bits(),
            },
            Post {
                pass: 4,
                word1: 0x1234_5678,
                word2: 0,
            },
        ]);
        let l: Vec<_> = t.lines().collect();
        assert_eq!(l[1], "3 0x95122 3F000000 5e-1");
        assert!(l[2].starts_with("4 word1=0x12345678 00000000"));
    }

    #[test]
    fn node_posts_carry_data_words_and_are_listed_by_word() {
        // `Tap::post` records what the engine posts to a node: the DM word index, not a byte address
        let t = posts_text(&[Post {
            pass: 63,
            word1: 0xC1AB9,
            word2: 0x0012_4D68,
        }]);
        assert_eq!(
            t.lines().nth(1).unwrap(),
            "63 0xC1AB9 00124D68 1.680807e-39"
        );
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
