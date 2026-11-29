//! "Engine" selector of the Settings & Diagnostics dialog (OS & Wave Tables tab, bean `ns4-lle7`,
//! D246): the built-in engine (HLE, default) or the opt-in low-level engine (LLE). Shared by
//! `nd-matrix-1` and the DAW plugin through `os_update_panel`. It edits the **saved** choice.
//!
//! The engine is built once at start, so the panel keeps two readings apart: **Running this
//! session** is captured once in the constructor (flag, `NS4_ENGINE`, saved value, the start-up
//! update file and one probe of the backend) and never changes; **After restart** follows the saved
//! choice and the current update file. If LLE is chosen but cannot run, the built-in engine keeps
//! running and the panel says why; it never switches silently. There is no live switch.

#[cfg(test)]
mod support;
mod view;

use nord_core::engine_select::{self, EngineChoice, EngineKind, LleAvailability, LleBackend};
use nord_core::engine_status::{self, EngineStatus};
use nord_core::precision::{self, PrecisionMode};
use std::path::{Path, PathBuf};

/// One reading with the backend probe already run (a file that does not exist counts as not set).
fn read(
    args: &[String],
    env: Option<&str>,
    backend: &LleAvailability,
    saved: Option<&str>,
    os_update: Option<&Path>,
) -> EngineStatus {
    let file = os_update.filter(|p| p.exists());
    engine_status::status_with(args, env, saved, file, || backend.clone())
}

/// State of the engine selector.
pub struct EnginePanel {
    config: Option<PathBuf>,
    /// The saved value as text (unknown values stay visible in the notes).
    saved: Option<String>,
    /// The saved choice as a radio value (HLE when absent or unknown).
    requested: EngineKind,
    /// Command line and `NS4_ENGINE` of this run (read once, like `engine_select::startup`).
    args: Vec<String>,
    env: Option<String>,
    /// The LLE probe, run once at construction (it cannot change while the process runs).
    backend: LleAvailability,
    /// What was running when the app started: never recomputed.
    running: EngineStatus,
    precision: PrecisionMode,
    message: Option<String>,
}

impl EnginePanel {
    /// Reads the saved choice from `config`, the environment and the real backend probe. `args` is
    /// the command line of this run (`&[]` where there is no `--engine` flag, e.g. the plugin) and
    /// `os_update` the update file this session started with.
    pub fn new(config: Option<PathBuf>, args: &[String], os_update: Option<&Path>) -> Self {
        let env = std::env::var(engine_select::ENGINE_ENV).ok();
        Self::new_with(config, args, env, os_update, LleBackend::probe)
    }

    /// [`Self::new`] with the environment value and the probe given (no process state). An update
    /// file that does not exist counts as not set, like `engine_select::os_update_from`.
    pub fn new_with(
        config: Option<PathBuf>,
        args: &[String],
        env: Option<String>,
        os_update: Option<&Path>,
        probe: impl FnOnce() -> LleAvailability,
    ) -> Self {
        let mut message = None;
        let mut precision = PrecisionMode::Exact;
        let mut saved = None;
        match config.as_deref().map(nord_core::user_config::load) {
            Some(Ok(c)) => {
                let (p, notice) = precision::resolve(&[], None, c.precision.as_deref());
                precision = p;
                message = notice;
                saved = c.engine;
            }
            Some(Err(e)) => message = Some(format!("saved settings not read ({e}).")),
            None => {}
        }
        let requested = EngineKind::parse(saved.as_deref().unwrap_or("")).unwrap_or_default();
        let backend = probe();
        let running = read(args, env.as_deref(), &backend, saved.as_deref(), os_update);
        Self {
            config,
            saved,
            requested,
            args: args.to_vec(),
            env,
            backend,
            running,
            precision,
            message,
        }
    }

    /// The reading for the saved choice and `os_update`, with the probe result of the start.
    fn reading(&self, os_update: Option<&Path>) -> EngineStatus {
        let env = self.env.as_deref();
        read(
            &self.args,
            env,
            &self.backend,
            self.saved.as_deref(),
            os_update,
        )
    }

    /// The engine that was running at start (what this session plays), captured once.
    pub fn running(&self) -> &EngineStatus {
        &self.running
    }

    /// The engine that would run after a restart with the saved choice and `os_update`.
    pub fn after_restart(&self, os_update: Option<&Path>) -> EngineChoice {
        let mut c = self.reading(os_update).choice;
        c.precision = self.precision;
        c
    }

    /// The precision selector is live only while the LLE engine is the requested one.
    pub fn precision_enabled(&self) -> bool {
        self.requested == EngineKind::Lle
    }

    /// Chooses the SHARC float precision and saves it (plumbed to the LLE backend seam).
    pub fn select_precision(&mut self, mode: PrecisionMode) {
        self.precision = mode;
        self.message = Some(self.save_with("precision", |c| precision::save_choice(c, mode)));
    }

    /// Chooses `kind` and saves it; the running engine does not change.
    pub fn select(&mut self, kind: EngineKind) {
        self.requested = kind;
        self.saved = Some(kind.as_str().into());
        self.message = Some(self.save_with("engine", |c| engine_select::save_choice(c, kind)));
    }

    /// Runs `save` on the config path and words the outcome for the user.
    fn save_with(&self, what: &str, save: impl FnOnce(&Path) -> Result<(), String>) -> String {
        match &self.config {
            None => {
                "This system has no place to save settings; the choice lasts until you quit.".into()
            }
            Some(c) => match save(c) {
                Ok(()) => format!("Saved. Restart the app to apply the {what} choice."),
                Err(e) => format!("Not saved: {e}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::support::*;
    use super::*;
    #[test]
    fn default_is_hle_without_a_notice() {
        let p = panel(Some(config("default")), None, DOWN);
        let c = p.running().choice.clone();
        assert_eq!((c.effective, c.notice), (EngineKind::Hle, None));
    }

    #[test]
    fn running_is_captured_once_and_does_not_follow_later_changes() {
        // B1: start in HLE with no update file, then set a file and choose LLE while the probe
        // says Available: the engine that runs does not change, only "after restart" does
        let mut p = panel(Some(config("captured")), None, UP);
        assert_eq!(p.running().choice.effective, EngineKind::Hle);
        p.select(EngineKind::Lle);
        let f = file();
        assert_eq!(p.after_restart(Some(&f)).effective, EngineKind::Lle);
        assert_eq!(p.running().choice.effective, EngineKind::Hle);
        let all = draw(&mut p, Some(&f));
        assert!(all.contains("Running this session: Built-in"), "{all}");
        assert!(all.contains("After restart: Low-level"), "{all}");
        // the probe ran once, at construction: a panel built with a probe that fails if called twice
        let calls = std::cell::Cell::new(0);
        let q = EnginePanel::new_with(None, &[], None, None, || {
            calls.set(calls.get() + 1);
            LleAvailability::Available
        });
        let _ = (q.after_restart(Some(&f)), q.after_restart(None));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn choosing_lle_saves_it_and_falls_back_with_a_prompt_then_the_reason() {
        let c = config("lle");
        let mut p = panel(Some(c.clone()), None, DOWN);
        p.select(EngineKind::Lle);
        assert!(p.message.as_deref().unwrap().contains("Saved"));
        let f = file();
        let again = panel(Some(c), Some(&f), DOWN);
        assert_eq!(again.requested, EngineKind::Lle);
        let stub = again.running();
        assert_eq!(stub.choice.effective, EngineKind::Hle);
        assert!(stub.choice.notice.as_ref().unwrap().contains("no engine"));
        let no_file = again.after_restart(None);
        assert!(no_file.notice.unwrap().contains("Nord OS update file"));
    }

    #[test]
    fn lle_runs_when_the_probe_file_and_choice_are_there() {
        let c = config("runs");
        nord_core::engine_select::save_choice(&c, EngineKind::Lle).unwrap();
        let f = file();
        let p = panel(Some(c), Some(&f), UP);
        assert_eq!(p.running().choice.effective, EngineKind::Lle);
        let missing = Path::new("/definitely/not/here.zip");
        let gone = panel(Some(config("runs")), Some(missing), UP);
        assert_eq!(gone.running().choice.effective, EngineKind::Hle);
    }

    #[test]
    fn precision_is_saved_enabled_only_for_lle_and_a_bad_value_is_reported() {
        let c = config("precision");
        let mut p = panel(Some(c.clone()), None, DOWN);
        assert!(!p.precision_enabled());
        assert_eq!(p.after_restart(None).precision, PrecisionMode::Exact);
        p.select(EngineKind::Lle);
        assert!(p.precision_enabled());
        p.select_precision(PrecisionMode::Fast);
        let again = panel(Some(c.clone()), None, DOWN);
        assert_eq!(again.after_restart(None).precision, PrecisionMode::Fast);
        assert_eq!(again.requested, EngineKind::Lle);
        nord_core::user_config::update(&c, |u| u.precision = Some("half".into())).unwrap();
        let bad = panel(Some(c), None, DOWN);
        assert_eq!(bad.after_restart(None).precision, PrecisionMode::Exact);
        assert!(bad.message.unwrap().contains("half"));
    }

    #[test]
    fn a_corrupt_or_unsaveable_config_is_reported_not_fatal() {
        let c = config("bad");
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        std::fs::write(&c, "{ nope").unwrap();
        let p = panel(Some(c), None, DOWN);
        assert_eq!(p.requested, EngineKind::Hle);
        assert!(p.message.unwrap().contains("not read"));
        let mut none = panel(None, None, DOWN);
        none.select(EngineKind::Lle);
        assert!(none.message.unwrap().contains("no place to save"));
    }

    #[test]
    fn a_flag_beats_the_environment_beats_the_saved_choice_and_names_its_source() {
        let c = config("precedence");
        nord_core::engine_select::save_choice(&c, EngineKind::Lle).unwrap();
        let f = file();
        let env = EnginePanel::new_with(Some(c.clone()), &[], Some("hle".into()), Some(&f), UP);
        assert_eq!(env.running().choice.effective, EngineKind::Hle);
        assert_eq!(env.running().override_source, Some("NS4_ENGINE"));
        let args = vec!["x".to_string(), "--engine".into(), "lle".into()];
        let flag = EnginePanel::new_with(Some(c.clone()), &args, Some("hle".into()), Some(&f), UP);
        assert_eq!(flag.running().choice.effective, EngineKind::Lle);
        assert_eq!(flag.running().override_source, Some("--engine"));
        // a bad flag value reads as HLE like start-up, never as the saved LLE
        for bad in [
            vec!["--engine".to_string()],
            vec!["--engine".into(), String::new()],
        ] {
            let b = EnginePanel::new_with(Some(c.clone()), &bad, None, Some(&f), UP);
            assert_eq!(b.running().choice.effective, EngineKind::Hle);
            assert!(!b.running().notes.is_empty());
        }
    }

    #[test]
    fn an_unknown_saved_value_reads_as_hle_and_is_named() {
        let c = config("unknown");
        nord_core::user_config::update(&c, |u| u.engine = Some("turbo".into())).unwrap();
        let mut p = panel(Some(c), None, DOWN);
        assert_eq!(p.requested, EngineKind::Hle);
        assert!(p.running().notes[0].contains("turbo"));
        assert!(draw(&mut p, None).contains("turbo"));
    }

    #[test]
    fn saving_the_engine_keeps_text_size_and_the_update_path() {
        let c = config("keep");
        nord_core::user_config::update(&c, |u| {
            u.text_scale_percent = Some(150);
            u.os_update_path = Some("/os.zip".into());
        })
        .unwrap();
        let mut p = panel(Some(c.clone()), None, DOWN);
        p.select(EngineKind::Lle);
        p.select_precision(PrecisionMode::Fast);
        let u = nord_core::user_config::load(&c).unwrap();
        let got = (
            u.text_scale_percent,
            u.os_update_path.as_deref(),
            u.engine.as_deref(),
        );
        assert_eq!(got, (Some(150), Some("/os.zip"), Some("lle")));
        p.select(EngineKind::Hle);
        let u = nord_core::user_config::load(&c).unwrap();
        assert_eq!(
            (u.text_scale_percent, u.precision.as_deref()),
            (Some(150), Some("fast"))
        );
    }
}
