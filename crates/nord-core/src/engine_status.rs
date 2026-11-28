//! What the engine selector shows the user (bean `ns4-lle7`, D246): the saved choice, the
//! `NS4_ENGINE` override, the engine that runs this session and whether the LLE engine could run
//! here. Pure functions over explicit inputs (no process state), so the GUI and its tests call the
//! same code as the start-up path. The decision itself stays in [`engine_select::resolve`]; this
//! module only reads the inputs leniently and explains the result.
//!
//! An unknown value never aborts and never switches silently: it reads as the built-in engine (HLE)
//! and the note names the value and where it came from.

use crate::engine_select::{self, EngineChoice, EngineKind, LleAvailability, LleBackend};
use std::path::Path;

/// One reading of the engine settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineStatus {
    /// The saved choice (HLE when absent or unknown).
    pub saved: EngineKind,
    /// The `--engine` flag or `NS4_ENGINE` value of this run (HLE when the value is unknown).
    pub run_override: Option<EngineKind>,
    /// Where `run_override` came from: `--engine` or `NS4_ENGINE`.
    pub override_source: Option<&'static str>,
    /// What runs and why it may differ from the request.
    pub choice: EngineChoice,
    /// Whether the LLE engine exists in this build (ignores the update file); the probe ran once.
    pub backend: LleAvailability,
    /// An update file was passed. Callers pass only files that exist (`engine_select::os_update_from`).
    pub os_update_present: bool,
    /// Unknown or unreadable inputs that were ignored, one plain sentence each.
    pub notes: Vec<String>,
}

/// Parses one level leniently: `None` for absent or empty, HLE plus a note for an unknown value.
fn lenient(value: Option<&str>, what: &str, notes: &mut Vec<String>) -> Option<EngineKind> {
    let v = value.map(str::trim).filter(|v| !v.is_empty())?;
    match EngineKind::parse(v) {
        Ok(k) => Some(k),
        Err(e) => {
            notes.push(format!("{what}: {e}. The built-in engine is used."));
            Some(EngineKind::Hle)
        }
    }
}

/// The override of this run, parsed like `engine_select::requested`: the flag (through
/// `engine_select::from_args`, so a missing or empty value is an error there too, and start-up
/// runs HLE), then `NS4_ENGINE`. An error reads as HLE with a note.
fn run_override(
    args: &[String],
    env: Option<&str>,
    notes: &mut Vec<String>,
) -> (Option<EngineKind>, Option<&'static str>) {
    match engine_select::from_args(args) {
        Ok(Some(k)) => (Some(k), Some("--engine")),
        Err(e) => {
            notes.push(format!("{e}. The built-in engine is used."));
            (Some(EngineKind::Hle), Some("--engine"))
        }
        Ok(None) => {
            let k = lenient(env, engine_select::ENGINE_ENV, notes);
            (k, k.map(|_| engine_select::ENGINE_ENV))
        }
    }
}

/// Reads the command line, the environment value, the saved value and the update file (`None` =
/// not set) with `probe` as the LLE availability check, which runs once. Precedence: flag,
/// environment, saved value, HLE (the same order as `engine_select::requested`).
pub fn status_with(
    args: &[String],
    env: Option<&str>,
    saved: Option<&str>,
    os_update: Option<&Path>,
    probe: impl FnOnce() -> LleAvailability,
) -> EngineStatus {
    let mut notes = Vec::new();
    let (run_override, override_source) = run_override(args, env, &mut notes);
    let saved_kind = lenient(saved, "saved engine setting", &mut notes).unwrap_or_default();
    let requested = run_override.unwrap_or(saved_kind);
    let backend = probe();
    let choice = engine_select::resolve(requested, os_update, || backend.clone());
    EngineStatus {
        saved: saved_kind,
        run_override,
        override_source,
        choice,
        backend,
        os_update_present: os_update.is_some(),
        notes,
    }
}

/// [`status_with`] for the running process: reads `NS4_ENGINE` and the real backend probe.
pub fn status(args: &[String], saved: Option<&str>, os_update: Option<&Path>) -> EngineStatus {
    let env = std::env::var(engine_select::ENGINE_ENV).ok();
    status_with(args, env.as_deref(), saved, os_update, LleBackend::probe)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: fn() -> LleAvailability = || LleAvailability::Available;
    const DOWN: fn() -> LleAvailability = || LleAvailability::Unavailable("no engine".into());

    #[test]
    fn nothing_set_is_the_built_in_engine_without_notes() {
        let s = status_with(&[], None, None, None, DOWN);
        assert_eq!(s.saved, EngineKind::Hle);
        assert_eq!(s.run_override, None);
        assert_eq!(s.choice.effective, EngineKind::Hle);
        assert!(s.notes.is_empty() && !s.os_update_present);
    }

    #[test]
    fn the_environment_beats_the_saved_choice_which_beats_the_default() {
        let f = Path::new("os.zip");
        let s = status_with(&[], Some("lle"), Some("hle"), Some(f), UP);
        assert_eq!(s.saved, EngineKind::Hle);
        assert_eq!(s.run_override, Some(EngineKind::Lle));
        assert_eq!(s.choice.effective, EngineKind::Lle);
        let s = status_with(&[], Some("hle"), Some("lle"), Some(f), UP);
        assert_eq!(s.choice.effective, EngineKind::Hle);
        let s = status_with(&[], None, Some("lle"), Some(f), UP);
        assert_eq!(s.choice.effective, EngineKind::Lle);
        let s = status_with(&[], Some("  "), Some("lle"), Some(f), UP);
        assert_eq!(s.run_override, None);
    }

    #[test]
    fn an_unavailable_engine_falls_back_with_the_reason() {
        let f = Path::new("os.zip");
        let s = status_with(&[], None, Some("lle"), Some(f), DOWN);
        assert_eq!(s.choice.requested, EngineKind::Lle);
        assert_eq!(s.choice.effective, EngineKind::Hle);
        assert!(s.choice.notice.unwrap().contains("no engine"));
        assert_eq!(s.backend, LleAvailability::Unavailable("no engine".into()));
        let s = status_with(&[], None, Some("lle"), None, UP);
        assert_eq!(s.choice.effective, EngineKind::Hle);
        assert!(s.choice.notice.unwrap().contains("Nord OS update file"));
        assert_eq!(s.backend, LleAvailability::Available);
    }

    #[test]
    fn unknown_values_read_as_hle_and_say_where_they_came_from() {
        let s = status_with(&[], Some("jit"), Some("turbo"), None, DOWN);
        assert_eq!(s.choice.effective, EngineKind::Hle);
        assert_eq!(s.notes.len(), 2);
        assert!(s.notes[0].contains("NS4_ENGINE") && s.notes[0].contains("jit"));
        assert!(s.notes[1].contains("saved engine") && s.notes[1].contains("turbo"));
        // a bad environment value is a request for HLE, so a saved LLE does not take over
        let s = status_with(&[], Some("jit"), Some("lle"), Some(Path::new("o")), UP);
        assert_eq!(s.choice.effective, EngineKind::Hle);
    }

    #[test]
    fn the_process_reading_runs_the_real_probe() {
        // works whatever NS4_ENGINE holds in the test process
        let s = status(&[], Some("lle"), Some(Path::new("os.zip")));
        assert_eq!(
            s.choice.requested,
            s.run_override.unwrap_or(EngineKind::Lle)
        );
        assert_eq!(s.backend, LleBackend::probe());
    }

    #[test]
    fn the_flag_beats_the_environment_and_names_its_source() {
        let args = vec!["x".to_string(), "--engine".into(), "lle".into()];
        let s = status_with(&args, Some("hle"), None, Some(Path::new("o")), UP);
        assert_eq!(
            (s.run_override, s.override_source),
            (Some(EngineKind::Lle), Some("--engine"))
        );
        assert_eq!(s.choice.effective, EngineKind::Lle);
        let s = status_with(&[], Some("lle"), None, None, DOWN);
        assert_eq!(s.override_source, Some("NS4_ENGINE"));
        assert_eq!(
            status_with(&[], None, None, None, DOWN).override_source,
            None
        );
    }

    #[test]
    fn a_bad_flag_is_hle_with_a_note_like_start_up_even_over_a_saved_lle() {
        for bad in [
            vec!["--engine".to_string()],
            vec!["--engine".into(), "".into()],
        ] {
            let s = status_with(&bad, Some("lle"), Some("lle"), Some(Path::new("o")), UP);
            assert_eq!(s.choice.effective, EngineKind::Hle);
            assert_eq!(s.override_source, Some("--engine"));
            assert!(!s.notes.is_empty());
            let start = engine_select::startup_with(
                "t",
                &bad,
                Some("lle"),
                Some("lle"),
                None,
                Some(Path::new("o")),
            );
            assert_eq!(start.effective, s.choice.effective);
        }
    }

    #[test]
    fn the_probe_runs_once() {
        let n = std::cell::Cell::new(0);
        let s = status_with(&[], None, Some("lle"), Some(Path::new("o")), || {
            n.set(n.get() + 1);
            LleAvailability::Available
        });
        assert_eq!((n.get(), s.choice.effective), (1, EngineKind::Lle));
    }
}
