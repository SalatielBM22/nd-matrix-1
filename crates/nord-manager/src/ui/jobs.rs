//! Save and export run on a worker thread so the window stays responsive; the result comes back
//! through a channel and is applied on the next frame.

use super::text::{export_message, save_message, suggested_save_name};
use super::ManagerApp;
use crate::bundle;
use crate::error::ManagerError;
use crate::save;
use eframe::egui;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

/// What a background job does; decides what a success changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JobKind {
    /// Writes a backup: the pending changes clear only when it succeeds.
    Save,
    /// Writes a bundle: the plan is untouched.
    Export,
}

/// A running background job and the channel its message comes back on.
pub(super) struct Job {
    kind: JobKind,
    done: Receiver<Result<String, ManagerError>>,
}

impl Job {
    pub(super) fn new(kind: JobKind, done: Receiver<Result<String, ManagerError>>) -> Self {
        Self { kind, done }
    }
}

impl ManagerApp {
    /// Asks for a destination and writes the plan as a new backup in the background.
    pub(super) fn start_save(&mut self) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let base = &self.libs[plan.base];
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Nord Stage 4 backup", &["ns4b"])
            .set_file_name(suggested_save_name(&base.label));
        if let Some(dir) = base.path().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(dst) = dialog.save_file() else {
            return;
        };
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = save::save(&plan, &libs, &dst).map(|s| save_message(&s, &dst));
            let _ = tx.send(result);
        });
        self.job = Some(Job::new(JobKind::Save, rx));
        self.status = "Saving the backup... (this can take a few minutes)".into();
    }

    /// Asks for a destination and writes the chosen programs as a bundle in the background.
    pub(super) fn start_export(&mut self) {
        let picks = self.picks.clone();
        let Some(dst) = rfd::FileDialog::new()
            .add_filter("Nord Stage 4 bundle", &["ns4pbundle"])
            .set_file_name("My bundle.ns4pbundle")
            .save_file()
        else {
            return;
        };
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = bundle::export(&picks, &libs, &dst).map(|r| export_message(&r, &dst));
            let _ = tx.send(result);
        });
        self.job = Some(Job::new(JobKind::Export, rx));
        self.status = "Exporting the bundle...".into();
    }

    /// Applies the result of the running job, if it has finished.
    pub(super) fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        match job.done.try_recv() {
            Ok(Ok(message)) => {
                if job.kind == JobKind::Save {
                    if let Some(plan) = &mut self.plan {
                        plan.mark_saved();
                    }
                }
                self.status = message;
                self.error = None;
                self.job = None;
            }
            Ok(Err(e)) => {
                // Nothing was saved: the changes stay pending.
                self.error = Some(e.to_string());
                self.job = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.error = Some("the background job stopped unexpectedly".into());
                self.job = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::base;
    use crate::plan::Plan;

    fn dirty_app() -> ManagerApp {
        let mut app = ManagerApp::new();
        app.libs.push(base());
        let mut plan = Plan::new(0, &app.libs[0]);
        plan.clear((0, 0));
        app.plan = Some(plan);
        app
    }

    #[test]
    fn a_finished_save_clears_the_pending_changes() {
        let mut app = dirty_app();
        let (tx, rx) = channel();
        app.job = Some(Job::new(JobKind::Save, rx));
        tx.send(Ok("Saved.".to_string())).unwrap();
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_none());
        assert_eq!(app.status, "Saved.");
        assert!(!app.plan.as_ref().unwrap().is_dirty());
    }

    #[test]
    fn a_failed_save_keeps_the_changes_and_shows_the_error() {
        let mut app = dirty_app();
        let (tx, rx) = channel();
        app.job = Some(Job::new(JobKind::Save, rx));
        tx.send(Err(ManagerError::BaseNotAFile)).unwrap();
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_none());
        assert_eq!(app.error.as_deref(), Some("the base backup is not a file"));
        assert!(app.plan.as_ref().unwrap().is_dirty());
    }

    #[test]
    fn a_finished_export_leaves_the_plan_alone() {
        let mut app = dirty_app();
        let (tx, rx) = channel();
        app.job = Some(Job::new(JobKind::Export, rx));
        tx.send(Ok("Bundle saved.".to_string())).unwrap();
        app.poll_job(&egui::Context::default());
        assert!(app.plan.as_ref().unwrap().is_dirty());
    }

    #[test]
    fn a_running_job_stays_and_a_dead_one_is_reported() {
        let mut app = dirty_app();
        let (tx, rx) = channel::<Result<String, ManagerError>>();
        app.job = Some(Job::new(JobKind::Save, rx));
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_some(), "still running");
        drop(tx);
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_none());
        assert!(app.error.as_deref().unwrap().contains("stopped"));
    }
}
