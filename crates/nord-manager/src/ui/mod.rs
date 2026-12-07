//! The manager window: libraries on the left, the eight banks of the base backup in the centre.
//!
//! Every operation lives in the library modules (`plan`, `save`, `bundle`); this module only
//! draws and dispatches. State and file opening are here, the screens and the background jobs
//! are in the submodules.

mod banks;
mod jobs;
mod libraries;
mod text;
mod top_bar;

use crate::bundle::Pick;
use crate::library::Library;
use crate::plan::{Plan, SlotId};
use eframe::egui::{self, Color32};
use jobs::Job;
use std::path::{Path, PathBuf};
use text::{count, is_backup, is_openable};

/// Name in the window title (Portuguese: "Gerenciador ND").
pub const DISPLAY_NAME: &str = "ND Manager";

/// Changed slots are drawn in this colour (amber).
const CHANGED: Color32 = Color32::from_rgb(234, 179, 8);
/// The selected slot (cyan).
const SELECTED: Color32 = Color32::from_rgb(34, 211, 238);
/// Errors in the status line (red).
const ERROR: Color32 = Color32::from_rgb(248, 113, 113);

/// The state of the window.
#[derive(Default)]
pub struct ManagerApp {
    libs: Vec<Library>,
    /// The bank layout being edited; `None` until a `.ns4b` is open.
    plan: Option<Plan>,
    /// Library whose programs the left panel lists.
    view_lib: usize,
    /// Bank shown in the centre (`0` = A).
    bank: u16,
    selected: Option<SlotId>,
    /// Slot waiting for a destination click (move / swap).
    moving: Option<SlotId>,
    /// Text of the rename field.
    rename: String,
    /// Search text of the program list.
    filter: String,
    /// Programs ticked for the next bundle export.
    picks: Vec<Pick>,
    status: String,
    error: Option<String>,
    job: Option<Job>,
}

impl ManagerApp {
    /// An empty window with the start-up hint.
    pub fn new() -> Self {
        Self {
            status: "Open a .ns4b backup as the base and add .ns4pbundle bundles.".into(),
            ..Self::default()
        }
    }

    /// Opens a backup or bundle; the first `.ns4b` becomes the base of the plan.
    pub fn open_path(&mut self, path: &Path) {
        if !is_openable(path) {
            self.error = Some(format!("Unsupported file type: {}", path.display()));
            return;
        }
        if self.libs.iter().any(|l| l.path() == Some(path)) {
            self.status = "That file is already open.".into();
            return;
        }
        match Library::open(path) {
            Ok(lib) => {
                let id = self.libs.len();
                let mut status = format!(
                    "Opened {} ({}).",
                    lib.label,
                    count(lib.programs.len(), "program", "programs")
                );
                if lib.skipped_programs > 0 {
                    status.push_str(&format!(
                        " {} could not be read and {} left out.",
                        count(lib.skipped_programs, "program", "programs"),
                        if lib.skipped_programs == 1 {
                            "was"
                        } else {
                            "were"
                        },
                    ));
                }
                if self.plan.is_none() && is_backup(path) {
                    self.plan = Some(Plan::new(id, &lib));
                }
                self.libs.push(lib);
                self.view_lib = id;
                self.status = status;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Could not open it: {e}")),
        }
    }

    fn pick_and_open(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Nord backups and bundles", text::OPEN_EXTS)
            .add_filter("All files", &["*"])
            .pick_files()
        {
            for f in files {
                self.open_path(&f);
            }
        }
    }

    /// Draws one frame of the three panels.
    fn show(&mut self, ctx: &egui::Context) {
        self.poll_job(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            self.open_path(&p);
        }
        egui::TopBottomPanel::top("top").show(ctx, |ui| self.top_bar(ui));
        egui::SidePanel::left("libs")
            .default_width(380.0)
            .show(ctx, |ui| self.library_panel(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| self.banks(ui));
        });
    }
}

impl eframe::App for ManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::{archive, base, bundle, program};

    fn write_backup(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("nord-manager-{}-{name}", std::process::id()));
        let p = program(0, 0, None, None);
        std::fs::write(&path, archive(&[("Program/Bank A/One.ns4p", &p)])).unwrap();
        path
    }

    #[test]
    fn opening_the_wrong_type_a_missing_file_or_a_file_twice_is_reported() {
        let mut app = ManagerApp::new();
        app.open_path(Path::new("x.txt"));
        assert!(app
            .error
            .as_deref()
            .unwrap()
            .contains("Unsupported file type"));
        app.open_path(Path::new("/does/not/exist.ns4b"));
        assert!(app
            .error
            .as_deref()
            .unwrap()
            .starts_with("Could not open it"));
        assert!(app.plan.is_none());

        let path = write_backup("twice.ns4b");
        app.open_path(&path);
        assert!(app.plan.is_some(), "the first backup becomes the base");
        assert!(app.error.is_none());
        assert!(app.status.starts_with("Opened "));
        app.open_path(&path);
        assert_eq!(app.libs.len(), 1);
        assert_eq!(app.status, "That file is already open.");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_bundle_opened_first_does_not_become_the_base() {
        let path =
            std::env::temp_dir().join(format!("nord-manager-{}.ns4pbundle", std::process::id()));
        let p = program(6, 0, None, None);
        std::fs::write(&path, archive(&[("Program/Bank G/Lo-Fi.ns4p", &p)])).unwrap();
        let mut app = ManagerApp::new();
        app.open_path(&path);
        assert_eq!(app.libs.len(), 1);
        assert!(app.plan.is_none());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn every_screen_draws_without_panicking() {
        let mut app = ManagerApp::new();
        let ctx = egui::Context::default();
        // Empty window.
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.show(ctx));
        // Base backup, a bundle, a selected slot, a pick, a pending change.
        app.libs.push(base());
        app.libs.push(bundle());
        let mut plan = Plan::new(0, &app.libs[0]);
        plan.clear((0, 1));
        app.plan = Some(plan);
        app.selected = Some((0, 0));
        app.moving = Some((0, 0));
        app.picks
            .push(crate::bundle::pick(1, "Program/Bank G/Lo-Fi.ns4p"));
        for view in 0..2 {
            app.view_lib = view;
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.show(ctx));
        }
        app.selected = Some((3, 3));
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.show(ctx));
    }
}
