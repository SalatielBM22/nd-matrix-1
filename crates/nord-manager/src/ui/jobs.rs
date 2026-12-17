//! Save and export run on a worker thread so the window stays responsive; the result comes back
//! through a channel and is applied on the next frame.

use super::text::{export_message, save_message, suggested_save_name};
use super::ManagerApp;
use crate::bundle;
use crate::error::ManagerError;
use crate::library::Library;
use crate::plan::Plan;
use crate::save;
use eframe::egui;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

/// Outcome of a completed background job.
pub(super) enum JobOutcome {
    /// Backup written and reopened as the new base library alongside the snapshotted plan.
    Saved {
        message: String,
        written_plan: Box<Plan>,
        new_base: Box<Library>,
    },
    /// Bundle exported; the plan is untouched.
    Exported(String),
}

/// A running background job and the channel its outcome comes back on.
pub(super) struct Job {
    done: Receiver<Result<JobOutcome, ManagerError>>,
}

impl Job {
    pub(super) fn new(done: Receiver<Result<JobOutcome, ManagerError>>) -> Self {
        Self { done }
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
        if save::path_is_open(&self.libs, &dst) {
            self.error =
                Some(ManagerError::DestinationIsOpen(dst.display().to_string()).to_string());
            return;
        }
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = save::save(&plan, &libs, &dst).and_then(|s| {
                let new_base = Library::open(&dst)?;
                Ok(JobOutcome::Saved {
                    message: save_message(&s, &dst),
                    written_plan: Box::new(plan),
                    new_base: Box::new(new_base),
                })
            });
            let _ = tx.send(result);
        });
        self.job = Some(Job::new(rx));
        self.status = "Saving the backup... (this can take a few minutes)".into();
        self.error = None;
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
        if save::path_is_open(&self.libs, &dst) {
            self.error =
                Some(ManagerError::DestinationIsOpen(dst.display().to_string()).to_string());
            return;
        }
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = bundle::export(&picks, &libs, &dst)
                .map(|r| JobOutcome::Exported(export_message(&r, &dst)));
            let _ = tx.send(result);
        });
        self.job = Some(Job::new(rx));
        self.status = "Exporting the bundle...".into();
        self.error = None;
    }

    /// Applies the result of the running job, if it has finished.
    pub(super) fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        match job.done.try_recv() {
            Ok(Ok(JobOutcome::Saved {
                message,
                written_plan,
                new_base,
            })) => {
                let base_idx = written_plan.base;
                if let Some(slot) = self.libs.get_mut(base_idx) {
                    *slot = *new_base;
                }
                if let Some(plan) = &mut self.plan {
                    if let Some(base_lib) = self.libs.get(plan.base) {
                        plan.rebase_on_saved(&written_plan, base_lib);
                    }
                }
                self.status = message;
                self.error = None;
                self.job = None;
            }
            Ok(Ok(JobOutcome::Exported(message))) => {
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
    use crate::library::fixtures::{archive, base, program};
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
    fn a_finished_save_updates_the_base_and_keeps_concurrent_edits_dirty() {
        let mut app = dirty_app();
        let written_plan = app.plan.clone().unwrap();
        // Simulate the newly written backup on disk (only Bright at A:12 remains).
        let p = program(0, 1, None, None);
        let new_base =
            Library::from_bytes("out.ns4b", archive(&[("Program/Bank A/Bright.ns4p", &p)]))
                .unwrap();

        // User edits A:12 while the save is still running in the background.
        app.plan.as_mut().unwrap().rename((0, 1), "Bright Live");

        let (tx, rx) = channel();
        app.job = Some(Job::new(rx));
        tx.send(Ok(JobOutcome::Saved {
            message: "Saved.".to_string(),
            written_plan: Box::new(written_plan),
            new_base: Box::new(new_base),
        }))
        .unwrap();
        app.poll_job(&egui::Context::default());

        assert!(app.job.is_none());
        assert_eq!(app.status, "Saved.");
        assert_eq!(app.libs[0].label, "out.ns4b");
        let plan = app.plan.as_ref().unwrap();
        // A:11 clear is now baked into the new base (clean), while A:12 rename stays dirty!
        assert!(plan.get((0, 0)).is_none());
        assert_eq!(plan.get((0, 1)).unwrap().name, "Bright Live");
        assert!(plan.is_dirty());
        assert_eq!(plan.changes().len(), 1);
        assert_eq!(plan.changes()[0].0, (0, 1));
    }

    #[test]
    fn a_failed_save_keeps_the_changes_and_shows_the_error() {
        let mut app = dirty_app();
        let (tx, rx) = channel();
        app.job = Some(Job::new(rx));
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
        app.job = Some(Job::new(rx));
        tx.send(Ok(JobOutcome::Exported("Bundle saved.".to_string())))
            .unwrap();
        app.poll_job(&egui::Context::default());
        assert!(app.plan.as_ref().unwrap().is_dirty());
    }

    #[test]
    fn a_running_job_stays_and_a_dead_one_is_reported() {
        let mut app = dirty_app();
        let (tx, rx) = channel::<Result<JobOutcome, ManagerError>>();
        app.job = Some(Job::new(rx));
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_some(), "still running");
        drop(tx);
        app.poll_job(&egui::Context::default());
        assert!(app.job.is_none());
        assert!(app.error.as_deref().unwrap().contains("stopped"));
    }
}
