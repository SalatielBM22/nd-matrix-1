//! File access for the tool (the metric path itself never touches the file system).

use super::notes::{parse_notes, Note};
use super::signal::Signal;
use crate::wav_io::read_wav;
use std::path::Path;

/// Reads a WAV (float 32 or PCM 16, any channel count) into a sanitised [`Signal`].
pub fn load_signal(path: &Path) -> Result<Signal, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (ch, rate) = read_wav(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Signal::from_f32(&ch, rate))
}

/// Reads a note list (JSON, see [`super::notes`]).
pub fn load_notes(path: &Path) -> Result<Vec<Note>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_notes(&v).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav_io::write_wav;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("nord_audio_compare_files_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn wav_and_note_files_round_trip_and_errors_name_the_path() {
        let w = scratch("a.wav");
        std::fs::write(&w, write_wav(&[vec![0.5, -0.5]], 8_000)).unwrap();
        let s = load_signal(&w).unwrap();
        assert_eq!((s.rate, s.frames()), (8_000, 2));
        let nf = scratch("n.json");
        std::fs::write(&nf, r#"[{"start_s":0,"end_s":1}]"#).unwrap();
        assert_eq!(load_notes(&nf).unwrap().len(), 1);
        std::fs::write(&nf, "{not json").unwrap();
        assert!(load_notes(&nf).unwrap_err().contains("n.json"));
        let missing = scratch("missing.wav");
        assert!(load_signal(&missing).unwrap_err().contains("missing.wav"));
        std::fs::write(&w, b"junk").unwrap();
        assert!(load_signal(&w).unwrap_err().contains("bad WAV"));
    }
}
