#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Nord Stage 4 Standalone Application Entry Point.
//!
//! Launches the interactive 1:1 hardware control surface and spawns the
//! real-time CPAL audio host thread and MIDIR input listener.

use eframe::egui;
use nord_gui::audio::start_audio_and_midi;
use nord_gui::firmware_panel::{self, FirmwarePanelState, HeadlessRequest};
use nord_gui::library::BackupLibraryState;
use nord_gui::panel::{render_stage4_panel, Stage4PanelState};
use nord_gui::screenshot::{self, ShotPlan};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Default, PartialEq)]
struct CliArgs {
    screenshot_target: Option<PathBuf>,
    screenshot_scale: Option<f32>,
    screenshot_section: Option<nord_panel::Section>,
    screenshot_modern: Option<PathBuf>,
    screenshot_modern_size: Option<[f32; 2]>,
    screenshot_modern_overlay: Option<String>,
    initial_program: Option<PathBuf>,
    /// `--program A:14`: panel location to load from `--backup` (no file path).
    initial_slot: Option<String>,
    /// `.ns4b` files to open; the first is the primary bank, the rest are merged into it.
    initial_backups: Vec<PathBuf>,
    initial_piano: Option<PathBuf>,
    initial_sample: Option<PathBuf>,
    firmware: nord_core::render_opts::FirmwareOptions,
}

fn parse_cli_args<I: IntoIterator<Item = String>>(args: I) -> CliArgs {
    let mut parsed = CliArgs::default();
    let args: Vec<String> = args.into_iter().collect();
    // Invalid firmware flag values are reported by `main` before the window opens.
    parsed.firmware = nord_core::render_opts::FirmwareOptions::from_args(&args).unwrap_or_default();
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--screenshot" {
            if let Some(path) = iter.next() {
                parsed.screenshot_target = Some(PathBuf::from(path));
            }
        } else if arg == "--screenshot-scale" {
            parsed.screenshot_scale = iter.next().and_then(|v| v.parse().ok());
        } else if arg == "--screenshot-section" {
            parsed.screenshot_section = iter.next().and_then(|v| screenshot::parse_section(&v));
        } else if arg == "--screenshot-modern" {
            if let Some(path) = iter.next() {
                parsed.screenshot_modern = Some(PathBuf::from(path));
            }
        } else if arg == "--screenshot-modern-size" {
            if let Some(raw) = iter.next() {
                if let Some((w, h)) = raw.split_once('x') {
                    if let (Ok(wf), Ok(hf)) = (w.parse::<f32>(), h.parse::<f32>()) {
                        parsed.screenshot_modern_size = Some([wf, hf]);
                    }
                }
            }
        } else if arg == "--screenshot-modern-overlay" {
            parsed.screenshot_modern_overlay = iter.next();
        } else if arg == "--program" || arg == "-p" {
            if let Some(path) = iter.next() {
                if nord_gui::headless_load::parse_slot(&path).is_some() {
                    parsed.initial_slot = Some(path);
                } else {
                    parsed.initial_program = Some(PathBuf::from(path));
                }
            }
        } else if arg == "--backup" || arg == "-b" {
            if let Some(path) = iter.next() {
                parsed.initial_backups.push(PathBuf::from(path));
            }
        } else if arg == "--piano" {
            if let Some(path) = iter.next() {
                parsed.initial_piano = Some(PathBuf::from(path));
            }
        } else if arg == "--sample" {
            if let Some(path) = iter.next() {
                parsed.initial_sample = Some(PathBuf::from(path));
            }
        } else if !arg.starts_with('-') {
            let lower = arg.to_ascii_lowercase();
            if lower.ends_with(".ns4p") {
                parsed.initial_program = Some(PathBuf::from(arg));
            } else if lower.ends_with(".ns4b") {
                parsed.initial_backups.push(PathBuf::from(arg));
            } else if lower.ends_with(".npno") {
                parsed.initial_piano = Some(PathBuf::from(arg));
            } else if lower.ends_with(".nsmp4") {
                parsed.initial_sample = Some(PathBuf::from(arg));
            }
        }
    }
    parsed
}

/// Hard limit for `--screenshot` runs; the process exits non-zero when the PNG never arrives.
const SCREENSHOT_TIMEOUT_S: u64 = 20;

struct Stage4App {
    state: Stage4PanelState,
    library: BackupLibraryState,
    audio_handle: nord_gui::audio::AudioHandle,
    active_keys: Arc<[AtomicBool; 128]>,
    screenshot_target: Option<PathBuf>,
    modern_shot_target: Option<PathBuf>,
    shot: Option<ShotPlan>,
    shot_requested: bool,
    frame_count: u32,
    headless_load: nord_gui::headless_load::HeadlessLoad,
    firmware: FirmwarePanelState,
    os_update: nord_gui::os_update_panel::OsUpdatePanel,
    debug_dialog: nord_gui::debug_dialog::DebugDialogState,
    /// Text size option (issue #592): shown size, and where it is saved.
    text_scale: nord_gui::text_scale::TextScale,
    config_path: Option<PathBuf>,
    /// Window width the bar needs at the size in force, last sent as the minimum window size.
    min_width_sent: f32,
    modern: nord_gui::modern_ui::ModernUiState,
}

/// The backups the app opens at start: the `--backup` files win (several merge, D239), else the
/// saved sound library (`ns4 library set`, `NS4_LIBRARY`), the same one the DAW plugin plays
/// from, so the panel's program list is filled without a `.ns4b` next to the executable. Empty
/// leaves the library empty (the path field still offers a `.ns4b` found in the working
/// directory).
fn startup_backups(cli: Vec<PathBuf>, saved: Option<PathBuf>) -> Vec<PathBuf> {
    if cli.is_empty() {
        saved.into_iter().collect()
    } else {
        cli
    }
}

/// The program the app loads at start: `--program A:14` wins; else, like the hardware, which
/// boots into a program, the first location `A:11` of the opened library, so the display shows
/// a name and the keys sound without a dial turn. A `--program <file.ns4p>` or no open library
/// loads nothing.
fn startup_slot(slot: Option<String>, program_file: bool, library_open: bool) -> Option<String> {
    if slot.is_some() {
        slot
    } else if program_file || !library_open {
        None
    } else {
        Some("A:11".to_string())
    }
}

/// Appends `line` to `app.log` next to the settings file (`%APPDATA%\\ns4` on Windows), the
/// desktop app's counterpart of the plugin's `plugin.log`: a double-clicked app has no console,
/// so what it found at start (the saved library, the program it loaded) is readable afterwards.
/// A log that cannot be written is ignored.
fn app_log(line: &str) {
    if let Some(dir) = nord_core::user_config::default_config_path()
        .and_then(|c| c.parent().map(Path::to_path_buf))
    {
        app_log_to(&dir.join("app.log"), line);
    }
}

/// Appends one timestamped line to `path`, creating it; errors are ignored.
fn app_log_to(path: &Path, line: &str) {
    use std::io::Write;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "[{secs}] {line}");
    }
}

/// The saved library of `ns4 library set` (`NS4_LIBRARY` overrides it; `none` disables it).
fn saved_library() -> Option<PathBuf> {
    let env = std::env::var(nord_core::library_setting::LIBRARY_ENV).ok();
    let config = nord_core::user_config::default_config_path();
    nord_core::library_setting::effective_path(env.as_deref(), config.as_deref())
}

impl Stage4App {
    fn new(cc: &eframe::CreationContext<'_>, cli: CliArgs) -> Self {
        if cli.screenshot_target.is_some() {
            nord_gui::style::setup_nord_visuals(&cc.egui_ctx);
        } else {
            nord_gui::modern_ui::apply_modern_visuals(&cc.egui_ctx);
        }

        let active_keys = Arc::new(std::array::from_fn(|_| AtomicBool::new(false)));
        let audio_handle = start_audio_and_midi(Arc::clone(&active_keys));
        let os_update = nord_gui::os_update_panel::OsUpdatePanel::with_args(
            nord_core::user_config::default_config_path(),
            std::env::var("NS4_WAVE_TABLES").ok().as_deref(),
            &std::env::args().collect::<Vec<_>>(),
        );
        let mut modern = nord_gui::modern_ui::ModernUiState::new(os_update.is_loaded());
        if cli.screenshot_target.is_none() {
            if let Some(prefs_path) = nord_gui::modern_ui::persist::default_prefs_path() {
                if let Some(prefs) = nord_gui::modern_ui::persist::load_from(&prefs_path) {
                    let saved_audio = nord_gui::modern_ui::persist::apply(&prefs, &mut modern);
                    if let Some(devs) = audio_handle.audio_devices() {
                        if !matches!(
                            saved_audio,
                            nord_gui::audio::audio_devices::AudioDeviceChoice::SystemDefault
                        ) {
                            devs.select(saved_audio);
                        }
                    }
                }
            }
        }
        if cli.screenshot_target.is_some() {
            modern.use_classic_panel = true;
            modern.setup_wizard_open = false;
        }

        let config_path = nord_core::user_config::default_config_path();
        // A screenshot run always shows the plain 100 % panel, whatever the user saved.
        let text_scale = if cli.screenshot_target.is_some() {
            Default::default()
        } else {
            nord_gui::text_scale::load(config_path.as_deref())
        };
        let state = Stage4PanelState {
            use_baked_plate: true,
            ..Default::default()
        };

        if let Some(overlay) = cli.screenshot_modern_overlay.as_deref() {
            modern.use_classic_panel = false;
            modern.setup_wizard_open = overlay == "setup";
            modern.browser_open = overlay == "browser";
            modern.settings_open = overlay == "settings";
            modern.save_modal_open = overlay == "save";
            if overlay == "none" {
                modern.setup_wizard_open = false;
            }
        }
        let mut app = Self {
            state,
            library: BackupLibraryState::new(),
            audio_handle,
            active_keys,
            screenshot_target: None,
            modern_shot_target: cli.screenshot_modern,
            shot: cli
                .screenshot_target
                .map(|t| ShotPlan::new(t, cli.screenshot_section, cli.screenshot_scale)),
            shot_requested: false,
            frame_count: 0,
            headless_load: nord_gui::headless_load::HeadlessLoad::default(),
            firmware: FirmwarePanelState::new(nord_gui::firmware_panel::live::live_options(
                cli.firmware,
            )),
            os_update,
            debug_dialog: nord_gui::debug_dialog::DebugDialogState::default(),
            text_scale,
            config_path,
            min_width_sent: 0.0,
            modern,
        };
        nord_gui::text_scale::apply(&cc.egui_ctx, text_scale, &mut app.state.baked_zoom);
        app.firmware.push(&app.audio_handle);
        if let Some(plan) = &app.shot {
            app.state.view = plan.view();
        }

        let program_file = cli.initial_program.is_some();
        if let Some(path) = cli.initial_program {
            if let Ok(bytes) = std::fs::read(&path) {
                let stem = path.file_stem().and_then(|s| s.to_str());
                app.load_program_from_bytes(&bytes, stem);
            } else {
                eprintln!("[GUI] Could not read program file: {}", path.display());
            }
        }
        let explicit = !cli.initial_backups.is_empty();
        let saved = if app.modern.auto_load_banks || explicit {
            saved_library().or_else(|| {
                let p = PathBuf::from(app.modern.bank_path_input.trim().trim_matches('"'));
                p.is_file().then_some(p)
            })
        } else {
            None
        };
        let extra_saved: Vec<PathBuf> = if app.modern.auto_load_banks {
            app.modern
                .extra_bank_paths
                .iter()
                .map(|s| PathBuf::from(s.trim().trim_matches('"')))
                .filter(|p| p.is_file())
                .collect()
        } else {
            Vec::new()
        };
        for path in startup_backups(cli.initial_backups, saved)
            .into_iter()
            .chain(extra_saved)
        {
            match app.library.add_backup_path(&path) {
                Ok(report) if explicit => {
                    if report.primary {
                        app.modern.bank_path_input = path.display().to_string();
                    }
                    app.debug_dialog
                        .open_tab(nord_gui::debug_dialog::DebugTab::Library);
                }
                Ok(report) => {
                    if report.primary {
                        app.modern.bank_path_input = path.display().to_string();
                    }
                    println!("[GUI] Opened/merged library: {}", path.display());
                    app_log(&format!(
                        "opened library {} ({} programs)",
                        path.display(),
                        app.library.programs.len()
                    ));
                }
                Err(e) => {
                    eprintln!("[GUI] Could not open backup '{}': {e}", path.display());
                    app_log(&format!("could not open library {}: {e}", path.display()));
                    app.library.error_message = Some(e);
                }
            }
        }
        let restored_last = if !program_file && cli.initial_slot.is_none() && app.library.is_open()
        {
            if let Some(entry) = app.modern.last_program_entry.clone() {
                if app.library.programs.iter().any(|p| p == &entry) {
                    app_log(&format!("restored last program {entry}"));
                    app.library
                        .load_program_entry(&entry, &mut app.state, &app.audio_handle);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };
        if !restored_last {
            if let Some(slot) = startup_slot(cli.initial_slot, program_file, app.library.is_open())
            {
                app_log(&format!("startup program {slot}"));
                app.headless_load = nord_gui::headless_load::HeadlessLoad::new(Some(&slot));
            }
        }
        if let Some(path) = cli.initial_piano {
            app.library.request_piano_file(path, false);
        }
        if let Some(path) = cli.initial_sample {
            app.library.request_sample_file(path, 0);
        }

        app
    }

    /// Keys, then make the context show the chosen text size (and keep the window wide enough for
    /// the bar at that size).
    fn update_text_scale(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        if nord_gui::text_scale::handle_keys(ctx, &mut self.text_scale) {
            self.save_text_scale();
        }
        nord_gui::text_scale::apply(ctx, self.text_scale, &mut self.state.baked_zoom);
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let min_w = nord_gui::text_scale::min_window_width(monitor.map(|m| m.x));
        let min_h = nord_gui::text_scale::min_window_height(monitor.map(|m| m.y));
        if (min_w - self.min_width_sent).abs() > 0.5 {
            self.min_width_sent = min_w;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                min_w, min_h,
            )));
        }
    }

    fn save_text_scale(&self) {
        if let Err(e) = nord_gui::text_scale::save(self.config_path.as_deref(), self.text_scale) {
            eprintln!("[GUI] Could not save the text size: {e}");
        }
    }

    fn load_program_from_bytes(&mut self, bytes: &[u8], title_override: Option<&str>) -> bool {
        let decoded = nord_core::cbin::CbinFile::parse(bytes)
            .and_then(|cbin| nord_core::cbin::ProgramDecoded::from_cbin_file(&cbin));
        match decoded {
            Ok(mut prog) => {
                if let Some(title) = title_override {
                    if !title.is_empty() {
                        prog.name = title.to_string();
                    }
                }
                println!(
                    "[GUI] Loaded program: {} (category=0x{:02X})",
                    prog.name, prog.category_id
                );
                self.state.apply_program(&prog);
                // Through `send_command` so the control thread's shadow engine sees it too.
                let _ = self
                    .audio_handle
                    .send_command(nord_gui::audio::AudioCommand::LoadProgram(Box::new(prog)));
                true
            }
            Err(e) => {
                eprintln!("[GUI] Failed to parse .ns4p program: {e:?}");
                false
            }
        }
    }
}

impl eframe::App for Stage4App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.state.use_baked_plate && self.shot.is_none() {
            egui::Rgba::TRANSPARENT.to_array()
        } else {
            egui::Rgba::from(nord_gui::style::CHASSIS_BASE).to_array()
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.shot.is_none() && self.modern_shot_target.is_none() {
            let open_banks: Vec<String> = self
                .library
                .bank_paths()
                .into_iter()
                .map(|b| b.display().to_string())
                .collect();
            if let Some(first) = open_banks.first() {
                self.modern.bank_path_input = first.clone();
                self.modern.extra_bank_paths = open_banks.into_iter().skip(1).collect();
            }
            let bank_trimmed = self.modern.bank_path_input.trim().trim_matches('"');
            if !bank_trimmed.is_empty() {
                nord_gui::modern_ui::persist::persist_library_path(Path::new(bank_trimmed));
            }
            if let Some(prefs_path) = nord_gui::modern_ui::persist::default_prefs_path() {
                let audio_dev =
                    self.audio_handle
                        .audio_devices()
                        .and_then(|d| match d.snapshot().choice {
                            nord_gui::audio::audio_devices::AudioDeviceChoice::Named(n) => Some(n),
                            nord_gui::audio::audio_devices::AudioDeviceChoice::SystemDefault => {
                                None
                            }
                        });
                let prefs = nord_gui::modern_ui::persist::snapshot(&self.modern, audio_dev);
                let _ = nord_gui::modern_ui::persist::save_to(&prefs_path, &prefs);
            }
        }
        eprintln!("[Audio] {}", self.audio_handle.meter().snapshot().summary());
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;
        // Track live window size & position for Issue #767 persistence on close
        if self.shot.is_none() && self.modern_shot_target.is_none() {
            let (inner, outer, minimized) = ctx.input(|i| {
                let vp = i.viewport();
                (vp.inner_rect, vp.outer_rect, vp.minimized.unwrap_or(false))
            });
            if !minimized {
                if let Some(r) = inner {
                    if let Some(sz) = nord_gui::modern_ui::persist::sanitize_window_size(Some([
                        r.width(),
                        r.height(),
                    ])) {
                        self.modern.window_size = Some(sz);
                    }
                }
                if let Some(r) = outer.or(inner) {
                    if let Some(pos) =
                        nord_gui::modern_ui::persist::sanitize_window_pos(Some([r.min.x, r.min.y]))
                    {
                        self.modern.window_pos = Some(pos);
                    }
                }
            }
        }
        self.update_text_scale(ctx);
        self.library
            .poll_results(&mut self.state, &self.audio_handle);
        if self
            .headless_load
            .drive(&mut self.state, &self.library, &self.audio_handle)
        {
            self.frame_count = 1; // a screenshot waits for the program to be loaded
        }

        // Handle drag and drop of .ns4p, .ns4b, .npno, and .nsmp4 files
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = &file.path {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase());
                match ext.as_deref() {
                    Some("ns4b") => {
                        let label = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("bank")
                            .to_string();
                        match self.library.add_backup_path(path) {
                            Ok(report) => {
                                let all: Vec<String> = self
                                    .library
                                    .bank_paths()
                                    .into_iter()
                                    .map(|b| b.display().to_string())
                                    .collect();
                                if let Some(first) = all.first() {
                                    self.modern.bank_path_input = first.clone();
                                    nord_gui::modern_ui::persist::persist_library_path(Path::new(
                                        first,
                                    ));
                                }
                                self.modern.extra_bank_paths = all.into_iter().skip(1).collect();
                                let now = ctx.input(|i| i.time);
                                self.modern.show_toast(report.summary(&label), now);
                            }
                            Err(e) => {
                                let now = ctx.input(|i| i.time);
                                self.modern.show_toast(format!("Error: {e}"), now);
                            }
                        }
                    }
                    Some("npno") => {
                        self.library
                            .request_piano_file(path.clone(), self.library.piano_slot_b);
                    }
                    Some("nsmp4") => {
                        self.library
                            .request_sample_file(path.clone(), self.library.synth_layer_idx);
                    }
                    Some("ns4p") => {
                        if let Ok(bytes) = std::fs::read(path) {
                            let stem = path.file_stem().and_then(|s| s.to_str());
                            self.load_program_from_bytes(&bytes, stem);
                        }
                    }
                    Some("exe") | Some("dmg") | Some("bin") | Some("zip") => {
                        let s = path.display().to_string();
                        self.modern.firmware_path_input = s.clone();
                        self.os_update.use_file(&s);
                    }
                    _ => {}
                }
            } else if let Some(bytes) = &file.bytes {
                self.library.load_dropped_bytes(&file.name, bytes);
            }
        }

        // Sync active keys from MIDI input into UI state
        for (i, pressed) in self.state.midi_active_keys.iter_mut().enumerate() {
            *pressed = self.active_keys[i].load(Ordering::Relaxed);
        }

        self.library.sync_piano_ui(&mut self.state);
        if self.shot.is_none() && !self.modern.use_classic_panel {
            nord_gui::modern_ui::render_modern_ui(
                ctx,
                &mut self.state,
                &mut self.modern,
                &self.audio_handle,
                &mut self.library,
                &mut self.os_update,
            );
        } else {
            if self.shot.is_none() {
                let before = self.firmware.opts;
                nord_gui::debug_dialog::show_debug_dialog(
                    ctx,
                    &mut self.debug_dialog,
                    &mut self.state,
                    &mut self.library,
                    &mut self.firmware,
                    &mut self.os_update,
                    &self.audio_handle,
                );
                if before != self.firmware.opts {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                        firmware_panel::window_title(&self.firmware.opts),
                    ));
                }
                self.library.handle_keys(ctx);
                self.library
                    .render_drawer(ctx, &mut self.state, &self.audio_handle);
            }

            // Transparent floating top bar ABOVE the keyboard, aligned to the keyboard's left/right edges
            if self.shot.is_none() {
                let screen = ctx.screen_rect();
                let plate_rect = ctx
                    .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("ns4_baked_plate_rect")))
                    .filter(|r| r.is_positive() && r.width() > 100.0)
                    .unwrap_or(screen);
                let left_pad = (plate_rect.left() - screen.left()).max(0.0);
                let bar_w = plate_rect.width().min(screen.width() - left_pad).max(200.0);

                egui::TopBottomPanel::top("ns4_floating_bar")
                    .exact_height(nord_gui::text_scale::bar_height())
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
                    .show(ctx, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if left_pad > 0.0 {
                                ui.add_space(left_pad);
                            }
                            ui.allocate_ui(
                                egui::vec2(bar_w, nord_gui::text_scale::px(18.0)),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    ui.spacing_mut().button_padding =
                                        egui::vec2(7.0, 1.5) * nord_gui::text_scale::factor();
                                    ui.horizontal(|ui| {
                                        let hw_pill = |ui: &mut egui::Ui, label: &str| {
                                            let rt = egui::RichText::new(label)
                                                .size(nord_gui::text_scale::px(9.0))
                                                .strong()
                                                .color(egui::Color32::from_rgb(236, 240, 244));
                                            ui.add(
                                                egui::Button::new(rt)
                                                    .fill(egui::Color32::from_rgba_unmultiplied(
                                                        20, 22, 26, 200,
                                                    ))
                                                    .stroke(egui::Stroke::new(
                                                        0.8_f32,
                                                        egui::Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 45,
                                                        ),
                                                    ))
                                                    .corner_radius(4.0),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        };
                                        if hw_pill(ui, "MODERN UI").clicked() {
                                            self.modern.use_classic_panel = false;
                                        }
                                        if hw_pill(ui, "OPEN .NS4B").clicked() {
                                            self.debug_dialog.open_tab(
                                                nord_gui::debug_dialog::DebugTab::Library,
                                            );
                                        }
                                        let dbg_label = if self.debug_dialog.open {
                                            "HIDE DEBUG"
                                        } else {
                                            "DEBUG"
                                        };
                                        if hw_pill(ui, dbg_label).clicked() {
                                            if self.debug_dialog.open {
                                                self.debug_dialog.open = false;
                                            } else {
                                                let tab = self.debug_dialog.tab;
                                                self.debug_dialog.open_tab(tab);
                                            }
                                        }
                                        if hw_pill(ui, "? HELP").clicked() {
                                            self.debug_dialog
                                                .open_tab(nord_gui::debug_dialog::DebugTab::Guide);
                                        }
                                        nord_gui::panel::baked_zoom::bar_controls(
                                            ui,
                                            &mut self.state.baked_zoom,
                                        );
                                        if self.shot.is_none()
                                            && nord_gui::text_scale::bar_controls(
                                                ui,
                                                &mut self.text_scale,
                                            )
                                        {
                                            self.save_text_scale();
                                        }

                                        // Draggable empty space between left pills and right window icons
                                        let drag_w = (ui.available_width()
                                            - nord_gui::text_scale::px(52.0))
                                        .max(12.0);
                                        let (_, drag_resp) = ui.allocate_exact_size(
                                            egui::vec2(drag_w, nord_gui::text_scale::px(16.0)),
                                            egui::Sense::click_and_drag(),
                                        );
                                        if drag_resp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::Grab);
                                        }
                                        if drag_resp.is_pointer_button_down_on()
                                            && drag_resp.dragged()
                                        {
                                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                        }

                                        // Vector Minimize button
                                        let (min_rect, min_resp) = ui.allocate_exact_size(
                                            egui::vec2(
                                                nord_gui::text_scale::px(22.0),
                                                nord_gui::text_scale::px(16.0),
                                            ),
                                            egui::Sense::click(),
                                        );
                                        let min_resp = min_resp
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        let min_bg = if min_resp.hovered() {
                                            egui::Color32::from_rgba_unmultiplied(46, 50, 58, 230)
                                        } else {
                                            egui::Color32::from_rgba_unmultiplied(20, 22, 26, 200)
                                        };
                                        ui.painter().rect_filled(min_rect, 4.0, min_bg);
                                        ui.painter().rect_stroke(
                                            min_rect,
                                            4.0,
                                            egui::Stroke::new(
                                                0.8_f32,
                                                egui::Color32::from_rgba_unmultiplied(
                                                    255, 255, 255, 45,
                                                ),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(
                                                    min_rect.center().x - 4.5,
                                                    min_rect.center().y + 1.5,
                                                ),
                                                egui::pos2(
                                                    min_rect.center().x + 4.5,
                                                    min_rect.center().y + 1.5,
                                                ),
                                            ],
                                            egui::Stroke::new(
                                                1.5_f32,
                                                egui::Color32::from_rgb(236, 240, 244),
                                            ),
                                        );
                                        if min_resp.clicked() {
                                            ctx.send_viewport_cmd(
                                                egui::ViewportCommand::Minimized(true),
                                            );
                                        }

                                        // Vector Close button
                                        let (cls_rect, cls_resp) = ui.allocate_exact_size(
                                            egui::vec2(
                                                nord_gui::text_scale::px(22.0),
                                                nord_gui::text_scale::px(16.0),
                                            ),
                                            egui::Sense::click(),
                                        );
                                        let cls_resp = cls_resp
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        let cls_bg = if cls_resp.hovered() {
                                            egui::Color32::from_rgb(184, 37, 42)
                                        } else {
                                            egui::Color32::from_rgba_unmultiplied(20, 22, 26, 200)
                                        };
                                        ui.painter().rect_filled(cls_rect, 4.0, cls_bg);
                                        ui.painter().rect_stroke(
                                            cls_rect,
                                            4.0,
                                            egui::Stroke::new(
                                                0.8_f32,
                                                egui::Color32::from_rgba_unmultiplied(
                                                    255, 255, 255, 45,
                                                ),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let c = cls_rect.center();
                                        let d = 3.8;
                                        let stroke = egui::Stroke::new(
                                            1.5_f32,
                                            egui::Color32::from_rgb(236, 240, 244),
                                        );
                                        ui.painter().line_segment(
                                            [c + egui::vec2(-d, -d), c + egui::vec2(d, d)],
                                            stroke,
                                        );
                                        ui.painter().line_segment(
                                            [c + egui::vec2(d, -d), c + egui::vec2(-d, d)],
                                            stroke,
                                        );
                                        if cls_resp.clicked() {
                                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                        }
                                    });
                                },
                            );
                        });
                    });
            }

            self.library.sync_piano_ui(&mut self.state);
            let bg_fill = if self.state.use_baked_plate {
                egui::Color32::TRANSPARENT
            } else {
                nord_gui::style::CHASSIS_BASE
            };
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(bg_fill))
                .show(ctx, |ui| {
                    render_stage4_panel(ui, &mut self.state, &self.audio_handle);
                });

            // Borderless window resize handles (right edge, bottom edge, bottom-right corner)
            if self.shot.is_none() {
                let screen = ctx.screen_rect();

                // Borderless window resize handles (right edge, bottom edge, bottom-right corner)
                let edge = 8.0;
                let corner_rect = egui::Rect::from_min_max(
                    egui::pos2(screen.right() - 14.0, screen.bottom() - 14.0),
                    screen.right_bottom(),
                );
                let right_rect = egui::Rect::from_min_max(
                    egui::pos2(screen.right() - edge, screen.top() + 18.0),
                    egui::pos2(screen.right(), screen.bottom() - 14.0),
                );
                let bottom_rect = egui::Rect::from_min_max(
                    egui::pos2(screen.left() + 14.0, screen.bottom() - edge),
                    egui::pos2(screen.right() - 14.0, screen.bottom()),
                );
                let handle_resize =
                    |r: egui::Rect, icon: egui::CursorIcon, dir: egui::ResizeDirection| {
                        let (hovered, pressed) = ctx.input(|i| {
                            let h = i.pointer.hover_pos().is_some_and(|p| r.contains(p));
                            let p = h && i.pointer.primary_pressed();
                            (h, p)
                        });
                        if hovered {
                            ctx.set_cursor_icon(icon);
                        }
                        if pressed {
                            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                        }
                    };
                handle_resize(
                    corner_rect,
                    egui::CursorIcon::ResizeNwSe,
                    egui::ResizeDirection::SouthEast,
                );
                handle_resize(
                    right_rect,
                    egui::CursorIcon::ResizeHorizontal,
                    egui::ResizeDirection::East,
                );
                handle_resize(
                    bottom_rect,
                    egui::CursorIcon::ResizeVertical,
                    egui::ResizeDirection::South,
                );
            }
        }
        // Screenshot capture: F12 (whole window), --screenshot-modern, or the CLI plan.
        if self.modern_shot_target.is_some() && !self.shot_requested && self.frame_count >= 6 {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        if let Some(plan) = &self.shot {
            // InnerSize is in points at egui's current scale (native x zoom).
            let ppp = ctx.pixels_per_point();
            let phys = ctx.input(|i| i.screen_rect().size()) * ctx.pixels_per_point();
            if !self.shot_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                    screenshot::inner_size_command(plan, ppp),
                ));
                if plan.ready(self.frame_count, phys) {
                    self.shot_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) && self.screenshot_target.is_none() {
            self.screenshot_target = Some(PathBuf::from("screenshot.png"));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }

        let events = ctx.input(|i| i.raw.events.clone());
        for event in &events {
            if let egui::Event::Screenshot { image, .. } = event {
                if let Some(plan) = self.shot.take() {
                    let ok = match plan.crop(image) {
                        Some(rgba) => rgba.save(&plan.target).map_err(|e| e.to_string()),
                        None => Err("empty crop".to_string()),
                    };
                    match ok {
                        Ok(()) => {
                            println!("Screenshot saved to {}", plan.target.display());
                            // Clean exit 0 (the normal close path ends with 0xcfffffff on Windows).
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("Failed to save screenshot: {e}");
                            std::process::exit(1);
                        }
                    }
                } else if let Some(target) = self.modern_shot_target.take() {
                    let [w, h] = image.size;
                    let pixels: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                        .collect();
                    let ok = image::RgbaImage::from_raw(w as u32, h as u32, pixels)
                        .ok_or_else(|| "invalid image dimensions".to_string())
                        .and_then(|rgba| rgba.save(&target).map_err(|e| e.to_string()));
                    match ok {
                        Ok(()) => {
                            println!("Modern screenshot saved to {}", target.display());
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("Failed to save modern screenshot: {e}");
                            std::process::exit(1);
                        }
                    }
                } else if let Some(target) = self.screenshot_target.take() {
                    let [w, h] = image.size;
                    let pixels: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                        .collect();
                    if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, pixels) {
                        match rgba.save(&target) {
                            Ok(()) => println!("Screenshot saved to {}", target.display()),
                            Err(e) => eprintln!("Failed to save screenshot: {e}"),
                        }
                    }
                }
            }
        }

        // Request repaint if keys are pressed or audio is playing
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn build_app_icon() -> egui::IconData {
    nord_gui::modern_ui::m1_window_icon()
}

fn main() -> eframe::Result<()> {
    let argv: Vec<String> = std::env::args().collect();
    // the saved Nord OS update file fills NS4_WAVE_TABLES (env and flags still win), before any thread
    nord_core::user_config::apply_saved_default();
    // the OLED fonts come from the same file; without one the built-in painter stays (D128)
    if let Err(e) = nord_core::oled_font::install_from_env() {
        eprintln!("nd-matrix-1: OLED fonts not loaded ({e}); using the built-in OLED text");
    }
    let firmware = match nord_core::render_opts::FirmwareOptions::from_args(&argv) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("nd-matrix-1: {e}");
            std::process::exit(2);
        }
    };
    if nord_gui::audio::probe::requested(&argv).is_some() {
        match nord_gui::audio::probe::run(&argv) {
            Ok(report) => println!("{report}"),
            Err(e) => {
                eprintln!("nd-matrix-1 --audio-probe: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let headless = HeadlessRequest::from_args(&argv);
    if headless.is_headless() {
        if headless.dump_options {
            println!("firmware options: {}", firmware.summary());
        }
        if let Some(wav) = &headless.self_test_wav {
            match firmware_panel::run_self_test(&firmware, Some(wav)) {
                Ok(report) => println!(
                    "{report}
wrote {}",
                    wav.display()
                ),
                Err(e) => {
                    eprintln!("nd-matrix-1 self-test failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        return Ok(());
    }
    // opt-in `--engine lle` (D2/D119): a fallback to the built-in engine prints why, never fatal
    let engine = nord_core::engine_select::startup("nd-matrix-1", &argv);
    // `--precision exact|fast` (LLE only): plumbed to the backend seam, ignored by HLE
    let _engine = nord_core::precision::apply_startup("nd-matrix-1", &argv, engine);
    let cli = parse_cli_args(argv);

    let is_shot = cli.screenshot_target.is_some() || cli.screenshot_modern.is_some();
    let saved_prefs = (!is_shot)
        .then(nord_gui::modern_ui::persist::default_prefs_path)
        .flatten()
        .and_then(|p| nord_gui::modern_ui::persist::load_from(&p));
    let init_size = cli
        .screenshot_modern_size
        .or_else(|| {
            saved_prefs
                .as_ref()
                .and_then(|p| nord_gui::modern_ui::persist::sanitize_window_size(p.window_size))
        })
        .unwrap_or([1360.0, 900.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(init_size)
        .with_min_inner_size([720.0, 520.0])
        .with_icon(build_app_icon())
        .with_title(firmware_panel::window_title(&cli.firmware));
    if let Some(pos) = saved_prefs
        .as_ref()
        .and_then(|p| nord_gui::modern_ui::persist::sanitize_window_pos(p.window_pos))
    {
        viewport = viewport.with_position(pos);
    }
    if is_shot {
        // Non-intrusive: off-screen, no focus, no taskbar entry, and a hard timeout.
        viewport = viewport
            .with_position([-32000.0, -32000.0])
            .with_active(false)
            .with_taskbar(false)
            .with_min_inner_size([16.0, 16.0]);
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(SCREENSHOT_TIMEOUT_S));
            eprintln!("nd-matrix-1: screenshot timed out after {SCREENSHOT_TIMEOUT_S} s");
            std::process::exit(3);
        });
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        nord_gui::branding::PRODUCT_NAME,
        native_options,
        Box::new(move |cc| Ok(Box::new(Stage4App::new(cc, cli)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_log_appends_timestamped_lines_and_ignores_an_unwritable_path() {
        let dir = std::env::temp_dir().join(format!("nd-app-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let log = dir.join("app.log");
        app_log_to(&log, "first");
        app_log_to(&log, "second");
        let text = std::fs::read_to_string(&log).expect("log written");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with('[') && lines[0].ends_with("] first"));
        assert!(lines[1].ends_with("] second"));
        std::fs::remove_dir_all(&dir).ok();
        app_log_to(&dir.join("missing").join("app.log"), "dropped"); // no parent: ignored
    }

    #[test]
    fn the_startup_program_is_the_cli_slot_else_a11_of_an_open_library() {
        let a14 = Some("A:14".to_string());
        assert_eq!(startup_slot(a14.clone(), false, true), a14.clone());
        assert_eq!(startup_slot(a14.clone(), true, false), a14);
        assert_eq!(startup_slot(None, false, true), Some("A:11".to_string()));
        assert_eq!(
            startup_slot(None, true, true),
            None,
            "a program file was given"
        );
        assert_eq!(
            startup_slot(None, false, false),
            None,
            "no library to load from"
        );
    }

    #[test]
    fn the_startup_backups_are_the_cli_ones_else_the_saved_library() {
        let cli = PathBuf::from("given.ns4b");
        let more = PathBuf::from("more.ns4b");
        let saved = PathBuf::from("saved.ns4b");
        assert_eq!(
            startup_backups(vec![cli.clone(), more.clone()], Some(saved.clone())),
            vec![cli.clone(), more]
        );
        assert_eq!(startup_backups(vec![cli.clone()], None), vec![cli]);
        assert_eq!(startup_backups(vec![], Some(saved.clone())), vec![saved]);
        assert!(startup_backups(vec![], None).is_empty());
    }

    #[test]
    fn test_app_icon_is_valid_64x64_rgba() {
        let icon = build_app_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        // Center pixel is opaque navy/bone, corner pixel is transparent.
        assert_eq!(icon.rgba[3], 0);
        assert_eq!(icon.rgba[(32 * 64 + 32) * 4 + 3], 255);
        // D251: the icon chassis is cool graphite-navy, never the old crimson (blue leads red).
        let chassis = (8 * 64 + 6) * 4;
        assert!(icon.rgba[chassis + 2] > icon.rgba[chassis]);
    }

    #[test]
    fn test_screenshot_command_exists() {
        let _ = egui::ViewportCommand::Screenshot(Default::default());
        let event = egui::Event::Screenshot {
            viewport_id: egui::ViewportId::ROOT,
            user_data: Default::default(),
            image: std::sync::Arc::new(egui::ColorImage::example()),
        };
        if let egui::Event::Screenshot { image, .. } = event {
            assert_eq!(image.width(), 128);
        }
    }

    #[test]
    fn test_active_keys_atomic_init() {
        let keys: Arc<[AtomicBool; 128]> =
            Arc::new(std::array::from_fn(|_| AtomicBool::new(false)));
        assert!(!keys[60].load(Ordering::Relaxed));
        keys[60].store(true, Ordering::Relaxed);
        assert!(keys[60].load(Ordering::Relaxed));
    }

    #[test]
    fn test_cli_program_argument_detection() {
        let parsed = parse_cli_args([
            "nd-matrix-1".to_string(),
            "--program".to_string(),
            "bank_a/patch.ns4p".to_string(),
            "--backup".to_string(),
            "restore.ns4b".to_string(),
            "--piano".to_string(),
            "grand.npno".to_string(),
            "--sample".to_string(),
            "strings.nsmp4".to_string(),
        ]);
        assert_eq!(
            parsed.initial_program,
            Some(PathBuf::from("bank_a/patch.ns4p"))
        );
        assert_eq!(parsed.initial_backups, vec![PathBuf::from("restore.ns4b")]);
        assert_eq!(parsed.initial_piano, Some(PathBuf::from("grand.npno")));
        assert_eq!(parsed.initial_sample, Some(PathBuf::from("strings.nsmp4")));

        let slot = parse_cli_args(["nd-matrix-1", "--program", "A:14"].map(String::from));
        assert_eq!(slot.initial_slot.as_deref(), Some("A:14"));
        assert_eq!(slot.initial_program, None, "a location is not a file");

        let positional = parse_cli_args(["nd-matrix-1".to_string(), "factory.ns4b".to_string()]);
        assert_eq!(
            positional.initial_backups,
            vec![PathBuf::from("factory.ns4b")]
        );

        let many = parse_cli_args(
            ["nord-stage4", "a.ns4b", "--backup", "b.ns4b", "C.NS4B"].map(String::from),
        );
        assert_eq!(
            many.initial_backups,
            ["a.ns4b", "b.ns4b", "C.NS4B"].map(PathBuf::from)
        );
    }

    #[test]
    fn test_cli_screenshot_flags() {
        let parsed = parse_cli_args(
            [
                "nd-matrix-1",
                "--screenshot",
                "o.png",
                "--screenshot-scale",
                "2",
                "--screenshot-section",
                "synth",
            ]
            .map(String::from),
        );
        assert_eq!(parsed.screenshot_target, Some(PathBuf::from("o.png")));
        assert_eq!(parsed.screenshot_scale, Some(2.0));
        assert_eq!(parsed.screenshot_section, Some(nord_panel::Section::Synth));
        let bad = parse_cli_args(["x", "--screenshot-section", "nope"].map(String::from));
        assert_eq!(bad.screenshot_section, None);
    }
}
