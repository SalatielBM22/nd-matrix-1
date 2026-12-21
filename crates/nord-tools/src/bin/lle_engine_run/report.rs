//! Report helpers of `lle_engine_run`: signal levels, timings and the message replay files.

use nord_lle::engine::LoggedMsg;
use std::fmt::Write as _;

/// `peak / rms / first non-zero tick` of one signal point.
pub fn stage(l: &nord_sharc::runner::audio_bus::Level) -> String {
    let first = l
        .first_nonzero_tick
        .map_or("-".to_string(), |t| t.to_string());
    format!("{:.6}/{:.6}/{first}/nf{}", l.peak, l.rms(), l.non_finite)
}

/// `(peak, rms, nonzero frames)` of the finite samples.
pub fn level(l: &[f32], r: &[f32]) -> (f32, f64, usize) {
    let v = || l.iter().chain(r).copied().filter(|x| x.is_finite());
    let peak = v().fold(0f32, |m, x| m.max(x.abs()));
    let ss: f64 = v().map(|x| f64::from(x).powi(2)).sum();
    let n = v().count().max(1) as f64;
    let nz = l
        .iter()
        .zip(r)
        .filter(|(a, b)| **a != 0.0 || **b != 0.0)
        .count();
    (peak, (ss / n).sqrt(), nz)
}

/// One `NAME.msgs` file per node: `--msg PASS:WORD=VALUE` tokens, the replay format of
/// `lle_sharc_bus` (`runner::msg::parse_msg_text`).
///
/// `dropped > 0` (the log hit its cap) writes [`MSGS_TRUNCATED_MARK`]; a stale mark of an earlier
/// run in `dir` is removed first, and the probe refuses to compare a marked dump.
pub fn write_msgs(
    dir: &std::path::Path,
    names: &[String],
    log: &[LoggedMsg],
    dropped: u64,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mark = dir.join(MSGS_TRUNCATED_MARK);
    if mark.exists() {
        std::fs::remove_file(&mark).map_err(|e| format!("{}: {e}", mark.display()))?;
    }
    if dropped > 0 {
        std::fs::write(
            &mark,
            format!("{dropped} routed messages were not logged (cap reached)\n"),
        )
        .map_err(|e| format!("{}: {e}", mark.display()))?;
    }
    for (i, n) in names.iter().enumerate() {
        let mut t = String::new();
        for m in log.iter().filter(|m| m.node == i) {
            let _ = writeln!(t, "--msg {}:{:#x}={:#x}", m.pass, m.word, m.value);
        }
        let f = dir.join(format!("{n}.msgs"));
        std::fs::write(&f, t).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    Ok(())
}

/// Marker written next to the routed `NAME.msgs` dumps when the message log hit its cap.
pub const MSGS_TRUNCATED_MARK: &str = "msgs-TRUNCATED.txt";

/// Marker written next to the unrouted dumps when the cap dropped writes; the probe refuses it.
pub const TRUNCATED_MARK: &str = "unrouted-TRUNCATED.txt";

/// One `unrouted-CHIP-coreK.msgs` file per `(comm, core)` that no chip owns: the DM word writes the
/// ARM made to it (`--msg 0:WORD=VALUE`, pass 0 because they have no node clock).
///
/// Stale `unrouted-*.msgs` of an earlier run in `dir` are removed first, and when `dropped > 0`
/// the file [`TRUNCATED_MARK`] says the dump is incomplete (it is removed otherwise).
pub fn write_unrouted(
    dir: &std::path::Path,
    unrouted: &[(u8, u8, u32, u32)],
    dropped: u64,
) -> Result<usize, String> {
    use std::collections::BTreeMap;
    let mut by: BTreeMap<(u8, u8), String> = BTreeMap::new();
    for &(comm, core, word, value) in unrouted {
        let _ = writeln!(
            by.entry((comm, core)).or_default(),
            "--msg 0:{word:#x}={value:#x}"
        );
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for old in entries.flatten().map(|e| e.path()) {
        let name = old.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let stale =
            (name.starts_with("unrouted-") && name.ends_with(".msgs")) || name == TRUNCATED_MARK;
        if stale {
            std::fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
    }
    if dropped > 0 {
        let f = dir.join(TRUNCATED_MARK);
        std::fs::write(
            &f,
            format!("{dropped} unowned writes were not kept (cap reached)\n"),
        )
        .map_err(|e| format!("{}: {e}", f.display()))?;
    }
    for ((comm, core), t) in &by {
        let chip = nord_lle::route::CHIP_NAMES
            .get(usize::from(*comm))
            .copied()
            .unwrap_or("?");
        let f = dir.join(format!("unrouted-{chip}-core{core}.msgs"));
        std::fs::write(&f, t).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    Ok(by.len())
}

pub fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_counts_nonzero_frames_and_ignores_non_finite() {
        let (p, _, nz) = level(&[0.0, 0.5, f32::NAN], &[0.0, 0.0, 0.0]);
        assert_eq!((p, nz), (0.5, 2));
        assert_eq!(level(&[], &[]).2, 0);
        assert_eq!(ms(2_500_000), 2.5);
    }

    #[test]
    fn a_stage_line_shows_peak_rms_and_the_first_non_zero_tick() {
        let mut l = nord_sharc::runner::audio_bus::Level::default();
        assert_eq!(stage(&l), "0.000000/0.000000/-/nf0");
        l.add(&[[0.0, 0.0], [0.5, -0.5], [f32::NAN, 0.0]], 7);
        assert_eq!(stage(&l), "0.500000/0.316228/7/nf1");
    }

    #[test]
    fn unrouted_writes_are_split_by_chip_and_core() {
        let dir = std::env::temp_dir().join(format!("lle_unrouted_{}", std::process::id()));
        let n =
            write_unrouted(&dir, &[(2, 1, 0x10, 7), (2, 1, 0x11, 8), (0, 2, 0x5, 1)], 0).unwrap();
        let a = std::fs::read_to_string(dir.join("unrouted-ORG-core1.msgs")).unwrap();
        let b = std::fs::read_to_string(dir.join("unrouted-FX-core2.msgs")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(n, 2);
        assert_eq!(a, "--msg 0:0x10=0x7\n--msg 0:0x11=0x8\n");
        assert_eq!(b, "--msg 0:0x5=0x1\n");
    }

    #[test]
    fn a_reused_dir_loses_stale_unrouted_files_and_marks_truncation() {
        let dir = std::env::temp_dir().join(format!("lle_stale_{}", std::process::id()));
        write_unrouted(&dir, &[(2, 1, 1, 1), (0, 2, 2, 2)], 5).unwrap();
        assert!(dir.join("unrouted-FX-core2.msgs").exists());
        assert!(dir.join(TRUNCATED_MARK).exists());
        write_unrouted(&dir, &[(2, 1, 1, 1)], 0).unwrap();
        let (stale, mark) = (
            dir.join("unrouted-FX-core2.msgs").exists(),
            dir.join(TRUNCATED_MARK).exists(),
        );
        let kept = dir.join("unrouted-ORG-core1.msgs").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!stale && !mark && kept);
    }

    #[test]
    fn a_capped_message_log_leaves_a_mark_that_a_later_full_run_removes() {
        let dir = std::env::temp_dir().join(format!("lle_msgmark_{}", std::process::id()));
        write_msgs(&dir, &["a".into()], &[], 7).unwrap();
        let marked = dir.join(MSGS_TRUNCATED_MARK).exists();
        write_msgs(&dir, &["a".into()], &[], 0).unwrap();
        let still = dir.join(MSGS_TRUNCATED_MARK).exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(marked && !still);
    }

    #[test]
    fn messages_are_written_one_replay_file_per_node() {
        let dir = std::env::temp_dir().join(format!("lle_msgs_{}", std::process::id()));
        let log = [LoggedMsg {
            node: 1,
            pass: 3,
            word: 0x10,
            value: 7,
        }];
        write_msgs(&dir, &["a".into(), "b".into()], &log, 0).unwrap();
        let b = std::fs::read_to_string(dir.join("b.msgs")).unwrap();
        let a = std::fs::read_to_string(dir.join("a.msgs")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            (b.as_str(), a.as_str()),
            (
                "--msg 3:0x10=0x7
",
                ""
            )
        );
    }
}
