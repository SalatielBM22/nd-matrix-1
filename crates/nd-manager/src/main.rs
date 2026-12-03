//! Gerenciador ND: window of the offline sound library manager (Portuguese UI).
//!
//! Left: the open libraries and the programs of the selected one. Centre: the eight banks of the
//! base backup, 64 slots each, as an 8 x 8 grid per bank. Every operation lives in the library
//! crate (`plan`, `save`, `bundle`); this file only draws and dispatches.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText};
use nd_manager::bundle::{self, Pick};
use nd_manager::library::Library;
use nd_manager::plan::{Plan, SlotId};
use nd_manager::save::{self, SaveSummary};
use nd_manager::{bank_letter, slot_label, BANKS, PER_BANK};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// Extensions the manager opens: the backup and every Nord bundle (same list as the emulator,
/// `nord-gui/src/file_picker.rs` `LIBRARY_EXTS`).
const OPEN_EXTS: &[&str] = &[
    "ns4b",
    "ns4pbundle",
    "ns3fb",
    "np4pbundle",
    "np5pbundle",
    "ne6pbundle",
    "ng2pbundle",
    "nw2pbundle",
];

/// Changed slots are drawn in this colour (amber).
const CHANGED: Color32 = Color32::from_rgb(234, 179, 8);
/// Width of a slot button: eight fit beside the library panel in a 1280 px window.
const SLOT_W: f32 = 104.0;
/// Longest name shown on a slot button (the full name is in the edit field).
const SLOT_CHARS: usize = 14;

/// The selected slot (cyan).
const SELECTED: Color32 = Color32::from_rgb(34, 211, 238);

/// A finished background job: the message to show.
type Job = Receiver<Result<String, String>>;

#[derive(Default)]
struct App {
    libs: Vec<Library>,
    plan: Option<Plan>,
    view_lib: usize,
    bank: u16,
    selected: Option<SlotId>,
    moving: Option<SlotId>,
    rename: String,
    filter: String,
    picks: Vec<(usize, String)>,
    status: String,
    error: Option<String>,
    job: Option<Job>,
    /// The running job is a save: the pending changes clear only when it succeeds.
    job_is_save: bool,
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gerenciador ND")
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    let mut app = App {
        status: "Abra um backup .ns4b como base e adicione pacotes .ns4pbundle.".into(),
        ..Default::default()
    };
    for arg in std::env::args().skip(1) {
        app.open_path(Path::new(&arg));
    }
    eframe::run_native("Gerenciador ND", opts, Box::new(|_| Ok(Box::new(app))))
}

/// `true` when `path` has an extension the manager opens.
fn is_openable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPEN_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// `true` when `path` is a backup (`.ns4b`), which can serve as the base.
fn is_backup(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ns4b"))
}

/// Default name of the saved backup: `<base>-organizado.ns4b` next to the base.
fn suggested_save_name(base: &str) -> String {
    let stem = base.strip_suffix(".ns4b").unwrap_or(base);
    format!("{stem}-organizado.ns4b")
}

/// One line about a finished save.
fn save_message(s: &SaveSummary, dst: &Path) -> String {
    let mut msg = format!(
        "Salvo em {}: {} programa(s), {} posição(ões) apagada(s), {} piano(s)/sample(s) copiado(s) ({:.1} MB).",
        dst.display(),
        s.programs,
        s.cleared,
        s.sounds_added.len(),
        s.sound_bytes as f64 / 1e6
    );
    if s.sounds_missing > 0 {
        msg.push_str(&format!(
            " Atenção: {} som(ns) usado(s) não estava(m) em nenhuma biblioteca aberta.",
            s.sounds_missing
        ));
    }
    msg
}

/// Text of a slot button: label and name.
fn slot_text(slot: SlotId, name: Option<&str>) -> String {
    let name = name.unwrap_or("—");
    let short: String = if name.chars().count() > SLOT_CHARS {
        name.chars().take(SLOT_CHARS - 1).chain(['…']).collect()
    } else {
        name.to_string()
    };
    format!("{}\n{short}", slot_label(slot.0, slot.1))
}

impl App {
    fn open_path(&mut self, path: &Path) {
        if !is_openable(path) {
            self.error = Some(format!("Tipo de arquivo não suportado: {}", path.display()));
            return;
        }
        if self.libs.iter().any(|l| l.path() == Some(path)) {
            self.status = "Esse arquivo já está aberto.".into();
            return;
        }
        match Library::open(path) {
            Ok(lib) => {
                let n = lib.programs.len();
                self.libs.push(lib);
                let id = self.libs.len() - 1;
                if self.plan.is_none() && is_backup(path) {
                    self.plan = Some(Plan::new(id, &self.libs[id]));
                }
                self.view_lib = id;
                self.status = format!("Aberto: {} ({n} programas).", self.libs[id].label);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Não foi possível abrir: {e}")),
        }
    }

    fn pick_and_open(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Backups e pacotes Nord", OPEN_EXTS)
            .add_filter("Todos os arquivos", &["*"])
            .pick_files()
        {
            for f in files {
                self.open_path(&f);
            }
        }
    }

    fn start_save(&mut self) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let base = &self.libs[plan.base];
        let dir = base.path().and_then(Path::parent).map(Path::to_path_buf);
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Backup Nord Stage 4", &["ns4b"])
            .set_file_name(suggested_save_name(&base.label));
        if let Some(d) = dir {
            dlg = dlg.set_directory(d);
        }
        let Some(dst) = dlg.save_file() else { return };
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = save::save(&plan, &libs, &dst).map(|s| save_message(&s, &dst));
            let _ = tx.send(r);
        });
        self.job = Some(rx);
        self.job_is_save = true;
        self.status = "Salvando o backup... (pode levar alguns minutos)".into();
    }

    fn start_export(&mut self) {
        let picks: Vec<Pick> = self
            .picks
            .iter()
            .map(|(lib, entry)| bundle::pick(*lib, entry))
            .collect();
        let Some(dst) = rfd::FileDialog::new()
            .add_filter("Pacote Nord Stage 4", &["ns4pbundle"])
            .set_file_name("Meu pacote.ns4pbundle")
            .save_file()
        else {
            return;
        };
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = bundle::export(&picks, &libs, &dst).map(|r| {
                format!(
                    "Pacote salvo em {}: {} programa(s), {} piano(s)/sample(s), {:.1} MB.",
                    dst.display(),
                    r.programs,
                    r.sounds,
                    r.bytes as f64 / 1e6
                )
            });
            let _ = tx.send(r);
        });
        self.job = Some(rx);
        self.job_is_save = false;
        self.status = "Exportando o pacote...".into();
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.job else { return };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                if self.job_is_save {
                    if let Some(p) = &mut self.plan {
                        p.mark_saved();
                    }
                }
                self.status = msg;
                self.error = None;
                self.job = None;
            }
            Ok(Err(e)) => {
                // Nothing was saved: the changes stay pending.
                self.error = Some(e);
                self.job = None;
            }
            Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let busy = self.job.is_some();
            if ui.button("📂 Abrir backup ou pacote...").clicked() {
                self.pick_and_open();
            }
            let dirty = self.plan.as_ref().is_some_and(Plan::is_dirty);
            if ui
                .add_enabled(
                    dirty && !busy,
                    egui::Button::new("💾 Salvar backup como..."),
                )
                .clicked()
            {
                self.start_save();
            }
            let label = format!(
                "📦 Exportar {} programa(s) como pacote...",
                self.picks.len()
            );
            if ui
                .add_enabled(!self.picks.is_empty() && !busy, egui::Button::new(label))
                .clicked()
            {
                self.start_export();
            }
            if let Some(p) = &self.plan {
                ui.separator();
                ui.label(format!(
                    "Base: {} · {} programas · {} alteração(ões) pendente(s)",
                    self.libs[p.base].label,
                    p.len(),
                    p.changes().len()
                ));
            }
        });
        ui.label(RichText::new(&self.status).small());
        if let Some(e) = &self.error {
            ui.label(
                RichText::new(e)
                    .small()
                    .color(Color32::from_rgb(248, 113, 113)),
            );
        }
    }

    fn library_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bibliotecas");
        let base = self.plan.as_ref().map(|p| p.base);
        for (i, lib) in self.libs.iter().enumerate() {
            let mark = if Some(i) == base { "★ " } else { "" };
            let text = format!("{mark}{} ({})", lib.label, lib.programs.len());
            ui.selectable_value(&mut self.view_lib, i, text);
        }
        if self.libs.is_empty() {
            ui.label("Nenhuma aberta. Arraste arquivos para esta janela.");
            return;
        }
        if base.is_none() {
            ui.label(RichText::new("Abra um .ns4b para ter os bancos a organizar.").small());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.filter);
        });
        let target = self
            .selected
            .or_else(|| self.plan.as_ref().and_then(|p| p.first_free((0, 0))));
        let lib_id = self.view_lib.min(self.libs.len() - 1);
        let filter = self.filter.to_lowercase();
        let mut place = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in &self.libs[lib_id].programs {
                if !filter.is_empty() && !p.name.to_lowercase().contains(&filter) {
                    continue;
                }
                ui.horizontal(|ui| {
                    let key = (lib_id, p.entry.clone());
                    let mut on = self.picks.contains(&key);
                    if ui
                        .checkbox(&mut on, "")
                        .on_hover_text("Incluir no pacote")
                        .changed()
                    {
                        if on {
                            self.picks.push(key);
                        } else {
                            self.picks.retain(|k| *k != key);
                        }
                    }
                    let can = self.plan.is_some() && target.is_some();
                    if ui
                        .add_enabled(can, egui::Button::new("Colocar"))
                        .on_hover_text("Colocar na posição selecionada (ou na primeira livre)")
                        .clicked()
                    {
                        place = target.map(|t| (t, p.entry.clone(), p.name.clone()));
                    }
                    let warn = if p.missing_sounds > 0 { " ⚠" } else { "" };
                    ui.label(format!("{} {}{warn}", slot_label(p.bank, p.loc), p.name))
                        .on_hover_text(sounds_tooltip(&p.sounds, p.missing_sounds));
                });
            }
        });
        if let (Some((slot, entry, name)), Some(plan)) = (place, &mut self.plan) {
            plan.place(slot, lib_id, &entry, &name);
            self.selected = Some(slot);
            self.rename = name;
        }
    }

    fn banks(&mut self, ui: &mut egui::Ui) {
        let Some(plan) = &mut self.plan else {
            ui.centered_and_justified(|ui| ui.label("Abra um backup .ns4b para ver os bancos."));
            return;
        };
        ui.horizontal(|ui| {
            for b in 0..BANKS {
                let text = format!("Banco {}", bank_letter(b));
                ui.selectable_value(&mut self.bank, b, text);
            }
        });
        let changed: Vec<SlotId> = plan.changes().iter().map(|(s, _)| *s).collect();
        let mut clicked = None;
        egui::Grid::new("slots").spacing([4.0, 4.0]).show(ui, |ui| {
            for loc in 0..PER_BANK {
                let slot = (self.bank, loc);
                let name = plan.get(slot).map(|s| s.name.as_str());
                let mut btn =
                    egui::Button::new(slot_text(slot, name)).min_size(egui::vec2(SLOT_W, 44.0));
                if self.selected == Some(slot) {
                    btn = btn.stroke(egui::Stroke::new(2.0_f32, SELECTED));
                } else if changed.contains(&slot) {
                    btn = btn.stroke(egui::Stroke::new(2.0_f32, CHANGED));
                }
                if ui.add(btn).clicked() {
                    clicked = Some(slot);
                }
                if loc % 8 == 7 {
                    ui.end_row();
                }
            }
        });
        if let Some(slot) = clicked {
            if let Some(from) = self.moving.take() {
                plan.swap(from, slot);
            }
            self.selected = Some(slot);
            self.rename = plan.get(slot).map(|s| s.name.clone()).unwrap_or_default();
        }
        ui.separator();
        let Some(slot) = self.selected else {
            ui.label("Clique numa posição para editar.");
            return;
        };
        ui.label(RichText::new(format!("Posição {}", slot_label(slot.0, slot.1))).strong());
        if let Some(s) = plan.get(slot).cloned() {
            ui.label(format!("Vem de: {} · {}", self.libs[s.lib].label, s.entry));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.rename);
                if ui.button("Renomear").clicked() {
                    plan.rename(slot, &self.rename);
                }
                if ui.button("Mover / trocar...").clicked() {
                    self.moving = Some(slot);
                }
                if ui.button("Apagar").clicked() {
                    plan.clear(slot);
                }
            });
            if self.moving == Some(slot) {
                ui.label(RichText::new("Clique na posição de destino.").color(SELECTED));
            }
        } else {
            ui.label(
                "Vazia. Use \"Colocar\" ao lado de um programa à esquerda para trazê-lo para cá.",
            );
        }
    }
}

fn sounds_tooltip(sounds: &[String], missing: usize) -> String {
    let mut s = if sounds.is_empty() {
        "Não usa pianos nem samples desta biblioteca.".to_string()
    } else {
        format!("Usa:\n{}", sounds.join("\n"))
    };
    if missing > 0 {
        s.push_str(&format!(
            "\n⚠ {missing} som(ns) não estão nesta biblioteca."
        ));
    }
    s
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_and_bundles_open_and_other_files_do_not() {
        assert!(is_openable(Path::new("Fábrica.NS4B")));
        assert!(is_openable(Path::new("Filipe.ns4pbundle")));
        assert!(is_openable(Path::new("x.ns3fb")));
        assert!(!is_openable(Path::new("x.ns4p")));
        assert!(!is_openable(Path::new("ns4b")));
        assert!(is_backup(Path::new("a.ns4b")));
        assert!(!is_backup(Path::new("a.ns4pbundle")));
    }

    #[test]
    fn texts_shown_to_the_user() {
        assert_eq!(
            suggested_save_name("Factory.ns4b"),
            "Factory-organizado.ns4b"
        );
        assert_eq!(slot_text((1, 9), Some("Pad")), "B:22\nPad");
        assert_eq!(slot_text((0, 0), None), "A:11\n—");
        assert_eq!(
            slot_text((0, 1), Some("Grand Imperial Hall")),
            "A:12\nGrand Imperia…"
        );
        let s = SaveSummary {
            programs: 2,
            sounds_missing: 1,
            ..Default::default()
        };
        let m = save_message(&s, Path::new("out.ns4b"));
        assert!(m.contains("2 programa(s)") && m.contains("Atenção: 1"));
        assert!(sounds_tooltip(&[], 2).contains("⚠ 2"));
        assert!(sounds_tooltip(&["Piano/G/A.npno".into()], 0).starts_with("Usa:"));
    }

    #[test]
    fn opening_a_file_twice_or_of_the_wrong_type_is_reported() {
        let mut app = App::default();
        app.open_path(Path::new("x.txt"));
        assert!(app.error.as_deref().unwrap().contains("não suportado"));
        app.open_path(Path::new("/nao/existe.ns4b"));
        assert!(app
            .error
            .as_deref()
            .unwrap()
            .contains("Não foi possível abrir"));
        assert!(app.plan.is_none());
    }
}
