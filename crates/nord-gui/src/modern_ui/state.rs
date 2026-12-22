//! UI state for the ND Matrix 1 Modern Responsive VST interface.

use crate::file_picker::{PendingPick, PickKind};
use nord_panel::menus::Value as MenuValue;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutMode {
    #[default]
    Auto,
    Inline,
    Stacked,
    Compact,
}

impl LayoutMode {
    /// Resolves the effective layout from the available viewport width.
    pub fn effective(self, width: f32) -> EffectiveLayout {
        match self {
            LayoutMode::Inline => EffectiveLayout::Inline,
            LayoutMode::Stacked => EffectiveLayout::Stacked,
            LayoutMode::Compact => EffectiveLayout::Compact,
            LayoutMode::Auto => {
                if width >= 1680.0 {
                    EffectiveLayout::Inline
                } else if width >= 820.0 {
                    EffectiveLayout::Stacked
                } else {
                    EffectiveLayout::Compact
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveLayout {
    Inline,
    Stacked,
    Compact,
}

impl EffectiveLayout {
    pub fn label(self) -> &'static str {
        match self {
            EffectiveLayout::Inline => "Inline",
            EffectiveLayout::Stacked => "2x2",
            EffectiveLayout::Compact => "Tabs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SectionTab {
    #[default]
    Organ,
    Piano,
    Synth,
    Effects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SynthSubTab {
    #[default]
    OscFilter,
    EnvLfo,
    ArpGate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExprMode {
    #[default]
    Wheels,
    XyPad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserScope {
    #[default]
    All,
    Organ,
    Piano,
    Synth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Library,
    Audio,
    System,
    Sound,
    Output,
    Pedal,
    Midi,
    AuxKb,
    Extern,
    Organize,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 10] = [
        SettingsTab::Library,
        SettingsTab::Audio,
        SettingsTab::System,
        SettingsTab::Sound,
        SettingsTab::Output,
        SettingsTab::Pedal,
        SettingsTab::Midi,
        SettingsTab::AuxKb,
        SettingsTab::Extern,
        SettingsTab::Organize,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Library => "Library & Firmware",
            SettingsTab::Audio => "Audio",
            SettingsTab::System => "System",
            SettingsTab::Sound => "Sound",
            SettingsTab::Output => "Output Routing",
            SettingsTab::Pedal => "Pedals",
            SettingsTab::Midi => "MIDI",
            SettingsTab::AuxKb => "Aux KB",
            SettingsTab::Extern => "Extern",
            SettingsTab::Organize => "Organize",
        }
    }
}

#[derive(Debug, Clone)]
pub struct UserPresetEntry {
    pub id: String,
    pub name: String,
    pub bank: String,
    pub category: String,
    pub notes: String,
    pub drawbars: [u8; 9],
    pub synth_cutoff: f32,
    pub synth_res: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickTarget {
    Firmware,
    PrimaryBank,
    MergeBank,
}

/// Complete state of the Modern VST UI shell (responsive layout, overlays, onboarding, presets).
pub struct ModernUiState {
    /// UI & font scale multiplier (default 1.0, range 0.85..=1.40).
    pub ui_scale: f32,
    pub layout: LayoutMode,
    pub active_section_tab: SectionTab,
    pub synth_sub_tab: SynthSubTab,
    pub expr_mode: ExprMode,
    pub aftertouch: f32,
    pub keybed_collapsed: bool,

    // Morph / Scene / Live / Transpose
    pub morph_assign_source: Option<u8>,
    pub scene_ii: bool,
    pub transpose: i8,
    pub bpm: f32,
    /// `Stage4PanelState::program_seq` last mirrored by `program_mirror.rs`.
    pub seen_program_seq: u32,
    pub pedal_tap: bool,

    // Per-section strip state (zones, sustain, pitch stick, aux kb) + Piano/FX/Synth extras
    pub organ_sus: bool,
    pub organ_pb: bool,
    pub piano_sus: bool,
    pub piano_pb: bool,
    pub piano_soft_rel: bool,
    pub piano_dyn_comp: u8,
    pub piano_unison: u8,
    pub synth_sus: bool,
    pub synth_pb: bool,
    /// Zone set, Aux KB flag and focus of every layer (see `zones.rs`).
    pub kb: super::zones::LayerKb,
    /// Synth bay values of layers B and C (layer A lives in the panel state).
    pub synth_view: [super::synth_view::SynthView; 2],
    /// Organ and Piano bay values of layer B (layer A lives in the panel and Modern UI state).
    pub organ_view_b: super::layer_views::OrganView,
    /// The B / C views before the last preset, for an Undo of it (`preset_undo.rs`).
    pub views_before_preset: Option<super::preset_undo::ViewsBefore>,
    pub piano_view_b: super::layer_views::PianoView,

    // Synth Env / LFO / Arp extras
    pub arp_steps: [bool; 16],
    pub arp_run: bool,
    pub arp_kb_sync: bool,
    pub arp_mst_clk: bool,
    pub arp_range_oct: u8,
    pub osc_env_amt: f32,
    pub mod_atk: f32,
    pub mod_dec: f32,
    pub mod_to_pitch: bool,
    pub lfo_shape_idx: usize,
    pub lfo_dest_idx: usize,
    pub lfo_rate: f32,
    pub lfo_amt: f32,
    pub lfo_sync: bool,
    pub synth_kb_hold: bool,
    pub synth_vibrato_idx: usize,
    pub synth_priority_idx: usize,

    // Effects secondary flags
    pub fx_dly_pp: bool,
    pub fx_dly_ana: bool,
    pub fx_comp_fast: bool,
    pub fx_rev_var: bool,
    pub fx_rev_bright: bool,

    // Live menu item values for all 8 hardware Settings menus
    pub menu_values: HashMap<&'static str, MenuValue>,

    // In-window overlays
    pub browser_open: bool,
    pub browser_scope: BrowserScope,
    pub browser_query: String,
    pub browser_fav_only: bool,
    pub browser_keep_open: bool,
    pub browser_selected: Option<String>,
    pub favorites: HashSet<String>,

    pub save_modal_open: bool,
    pub save_target_id: Option<String>,
    pub save_overwrite_sound: bool,
    pub save_name: String,
    pub save_bank: String,
    pub save_category: String,
    pub save_notes: String,
    pub dirty: bool,
    pub user_presets: Vec<UserPresetEntry>,
    pub next_user_seq: u32,

    pub settings_open: bool,
    pub settings_tab: SettingsTab,

    // First-run Quick Setup Wizard & Banner
    pub setup_wizard_open: bool,
    pub setup_banner_dismissed: bool,
    pub firmware_path_input: String,
    pub bank_path_input: String,
    /// Additional `.ns4b` banks / sample packs merged into the catalog (persisted on close).
    pub extra_bank_paths: Vec<String>,
    /// Whether saved `.ns4b` banks auto-load on startup (toggled in Settings -> Library).
    pub auto_load_banks: bool,
    /// Set by the desktop app only; `None` hides the update section (the plugin).
    pub updater: Option<crate::update::Updater>,
    /// Last loaded archive program entry path (restored on next launch instead of default A:11).
    pub last_program_entry: Option<String>,

    // Transient status toast
    pub toast: Option<(String, f64)>,

    // Theme mode: false = Dark Obsidian (default), true = Studio Light
    pub light_mode: bool,

    // Persisted window geometry (Issue #767)
    pub window_size: Option<[f32; 2]>,
    pub window_pos: Option<[f32; 2]>,

    /// Non-blocking native file dialog currently running on a worker thread.
    pub pending_pick: Option<(PickTarget, PendingPick)>,
    /// Whether opening a library from Modern UI overlays/drop persists to user `config.json`.
    pub persist_paths: bool,
    /// Whether Ctrl+K / Ctrl+S / Ctrl+Plus / Ctrl+Minus / Ctrl+0 act on this window. `false` in a
    /// DAW plugin editor: those chords belong to the host (Ctrl+S saves the project) and used to
    /// pop the Save modal or the Preset Browser over the UI.
    pub app_shortcuts: bool,
}

impl ModernUiState {
    /// Creates initial state; opens the Quick Setup Wizard automatically when no firmware
    /// file is configured yet (first launch).
    pub fn new(has_firmware_config: bool) -> Self {
        Self {
            ui_scale: 1.0,
            light_mode: false,
            window_size: None,
            window_pos: None,
            layout: LayoutMode::Auto,
            active_section_tab: SectionTab::Organ,
            synth_sub_tab: SynthSubTab::OscFilter,
            expr_mode: ExprMode::Wheels,
            aftertouch: 0.0,
            keybed_collapsed: false,
            morph_assign_source: None,
            scene_ii: false,
            transpose: 0,
            bpm: 120.0,
            seen_program_seq: 0,
            pedal_tap: false,
            organ_sus: true,
            organ_pb: false,
            piano_sus: true,
            piano_pb: false,
            piano_soft_rel: true,
            piano_dyn_comp: 1,
            piano_unison: 0,
            synth_sus: true,
            synth_pb: true,
            kb: super::zones::LayerKb::default(),
            synth_view: [super::synth_view::SynthView::default(); 2],
            organ_view_b: super::layer_views::OrganView::default(),
            views_before_preset: None,
            piano_view_b: super::layer_views::PianoView::default(),
            arp_steps: [
                true, false, true, false, true, true, false, true, true, false, true, false, true,
                true, true, false,
            ],
            arp_run: false,
            arp_kb_sync: true,
            arp_mst_clk: true,
            arp_range_oct: 2,
            osc_env_amt: 0.18,
            mod_atk: 0.08,
            mod_dec: 0.50,
            mod_to_pitch: false,
            lfo_shape_idx: 0,
            lfo_dest_idx: 0,
            lfo_rate: 0.42,
            lfo_amt: 0.22,
            lfo_sync: true,
            synth_kb_hold: false,
            synth_vibrato_idx: 1,
            synth_priority_idx: 0,
            fx_dly_pp: true,
            fx_dly_ana: false,
            fx_comp_fast: false,
            fx_rev_var: false,
            fx_rev_bright: false,
            menu_values: HashMap::new(),
            browser_open: false,
            browser_scope: BrowserScope::All,
            browser_query: String::new(),
            browser_fav_only: false,
            browser_keep_open: false,
            browser_selected: None,
            favorites: HashSet::new(),
            save_modal_open: false,
            save_target_id: None,
            save_overwrite_sound: true,
            save_name: String::new(),
            save_bank: "User Library".to_string(),
            save_category: "Split / Layer".to_string(),
            save_notes: String::new(),
            dirty: false,
            user_presets: Vec::new(),
            next_user_seq: 1,
            settings_open: false,
            settings_tab: SettingsTab::Library,
            setup_wizard_open: !has_firmware_config,
            setup_banner_dismissed: false,
            firmware_path_input: String::new(),
            bank_path_input: String::new(),
            extra_bank_paths: Vec::new(),
            auto_load_banks: true,
            updater: None,
            last_program_entry: None,
            toast: None,
            pending_pick: None,
            persist_paths: true,
            app_shortcuts: true,
        }
    }

    /// Starts a native file dialog for `target` on a worker thread unless one is already open.
    pub fn start_file_pick(&mut self, target: PickTarget) {
        if self.pending_pick.is_some() {
            return;
        }
        let kind = match target {
            PickTarget::Firmware => PickKind::OsUpdate,
            PickTarget::PrimaryBank | PickTarget::MergeBank => PickKind::BackupOrSound,
        };
        if let Some(pick) = PendingPick::open(kind) {
            self.pending_pick = Some((target, pick));
        }
    }

    /// True while a worker-thread file dialog is open.
    pub fn is_file_pick_open(&self) -> bool {
        self.pending_pick.is_some()
    }

    /// Toasts the queued library load errors (asynchronous `.npno` / `.sfz` decode failures) and
    /// empties the queue; with several, they share one toast (a toast replaces the previous one).
    pub fn toast_load_errors(&mut self, errors: &mut Vec<String>, now_secs: f64) {
        if errors.is_empty() {
            return;
        }
        let joined = errors
            .drain(..)
            .map(|e| format!("Error: {e}"))
            .collect::<Vec<_>>()
            .join(" | ");
        self.show_toast(joined, now_secs);
    }

    pub fn show_toast(&mut self, msg: impl Into<String>, now_secs: f64) {
        self.toast = Some((msg.into(), now_secs + 2.4));
    }

    pub fn active_toast(&self, now_secs: f64) -> Option<&str> {
        self.toast
            .as_ref()
            .and_then(|(m, until)| (now_secs < *until).then_some(m.as_str()))
    }

    /// Seconds until the showing toast is taken down; `None` when none shows.
    pub fn toast_remaining(&self, now_secs: f64) -> Option<f64> {
        self.toast
            .as_ref()
            .map(|(_, until)| until - now_secs)
            .filter(|left| *left > 0.0)
    }

    pub fn toggle_favorite(&mut self, key: &str) -> bool {
        if self.favorites.contains(key) {
            self.favorites.remove(key);
            false
        } else {
            self.favorites.insert(key.to_string());
            true
        }
    }

    pub fn is_favorite(&self, key: &str) -> bool {
        self.favorites.contains(key)
    }

    pub fn find_user_preset(&self, id: &str) -> Option<&UserPresetEntry> {
        self.user_presets.iter().find(|p| p.id == id)
    }

    /// Opens the Save modal pre-filled for overwriting/editing `target_id` if it is a user preset,
    /// or saving as a new preset otherwise. `target_is_active` controls whether the modal defaults
    /// to overwriting the target's sound with the active panel parameters.
    pub fn open_save_modal_for_current(&mut self, target_id: &str, prog_title: &str) {
        self.open_save_modal_for_target(target_id, prog_title, true);
    }

    /// Opens the Save modal for `target_id`, specifying whether `target_id` is the currently
    /// active program (`target_is_active`). When inactive, sound overwrite defaults to `false`
    /// so metadata edits preserve the target's saved sound.
    pub fn open_save_modal_for_target(
        &mut self,
        target_id: &str,
        prog_title: &str,
        target_is_active: bool,
    ) {
        if let Some(up) = self.find_user_preset(target_id).cloned() {
            self.save_target_id = Some(up.id);
            self.save_overwrite_sound = target_is_active;
            self.save_name = up.name;
            self.save_bank = up.bank;
            self.save_category = up.category;
            self.save_notes = up.notes;
        } else {
            self.save_target_id = None;
            self.save_overwrite_sound = true;
            self.save_name = prog_title.to_string();
        }
        self.save_modal_open = true;
    }

    /// Opens the Save modal in "Save as New Preset" mode.
    pub fn open_save_modal_new(&mut self, default_name: impl Into<String>) {
        self.save_target_id = None;
        self.save_overwrite_sound = true;
        self.save_name = default_name.into();
        self.save_notes.clear();
        self.save_modal_open = true;
    }

    pub fn save_new_user_preset(
        &mut self,
        drawbars: [u8; 9],
        synth_cutoff: f32,
        synth_res: f32,
    ) -> String {
        let id = format!("U:{:02}", self.next_user_seq);
        self.next_user_seq += 1;
        let name = if self.save_name.trim().is_empty() {
            format!("User Patch {}", id)
        } else {
            self.save_name.trim().to_string()
        };
        self.user_presets.insert(
            0,
            UserPresetEntry {
                id: id.clone(),
                name,
                bank: self.save_bank.clone(),
                category: self.save_category.clone(),
                notes: self.save_notes.trim().to_string(),
                drawbars,
                synth_cutoff,
                synth_res,
            },
        );
        self.save_target_id = None;
        self.save_overwrite_sound = true;
        self.browser_selected = Some(id.clone());
        self.dirty = false;
        id
    }

    /// Overwrites an existing user preset (`id`) in-place with the current modal fields and
    /// sound parameters. Returns the updated preset name if `id` exists.
    pub fn overwrite_user_preset(
        &mut self,
        id: &str,
        drawbars: [u8; 9],
        synth_cutoff: f32,
        synth_res: f32,
    ) -> Option<String> {
        let name = if self.save_name.trim().is_empty() {
            format!("User Patch {}", id)
        } else {
            self.save_name.trim().to_string()
        };
        let entry = self.user_presets.iter_mut().find(|p| p.id == id)?;
        entry.name = name.clone();
        entry.bank = self.save_bank.clone();
        entry.category = self.save_category.clone();
        entry.notes = self.save_notes.trim().to_string();
        entry.drawbars = drawbars;
        entry.synth_cutoff = synth_cutoff;
        entry.synth_res = synth_res;
        self.dirty = false;
        Some(name)
    }

    /// Updates only the metadata (name, bank, category, notes) of an existing user preset (`id`),
    /// preserving its saved sound parameters. Returns the updated preset name if `id` exists.
    pub fn update_user_preset_metadata(&mut self, id: &str) -> Option<String> {
        let name = if self.save_name.trim().is_empty() {
            format!("User Patch {}", id)
        } else {
            self.save_name.trim().to_string()
        };
        let entry = self.user_presets.iter_mut().find(|p| p.id == id)?;
        entry.name = name.clone();
        entry.bank = self.save_bank.clone();
        entry.category = self.save_category.clone();
        entry.notes = self.save_notes.trim().to_string();
        Some(name)
    }

    /// Overwrites only the sound parameters of an existing user preset (`id`), keeping its
    /// name, bank, category, and notes intact. Returns the preset name if `id` exists.
    pub fn overwrite_user_preset_sound(
        &mut self,
        id: &str,
        drawbars: [u8; 9],
        synth_cutoff: f32,
        synth_res: f32,
    ) -> Option<String> {
        let entry = self.user_presets.iter_mut().find(|p| p.id == id)?;
        entry.drawbars = drawbars;
        entry.synth_cutoff = synth_cutoff;
        entry.synth_res = synth_res;
        self.dirty = false;
        Some(entry.name.clone())
    }

    /// Removes a user preset by `id`, clearing any matching favorite or selection state.
    pub fn remove_user_preset(&mut self, id: &str) -> Option<UserPresetEntry> {
        let pos = self.user_presets.iter().position(|p| p.id == id)?;
        let removed = self.user_presets.remove(pos);
        self.favorites.remove(id);
        if self.browser_selected.as_deref() == Some(id) {
            self.browser_selected = None;
        }
        if self.save_target_id.as_deref() == Some(id) {
            self.save_target_id = None;
        }
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_reports_the_time_until_it_goes() {
        let mut m = ModernUiState::new(true);
        assert_eq!(m.toast_remaining(1.0), None);
        m.show_toast("x", 1.0);
        assert!((m.toast_remaining(2.0).unwrap() - 1.4).abs() < 1e-9);
        assert_eq!(m.toast_remaining(3.5), None);
    }

    #[test]
    fn queued_load_errors_share_one_toast_and_empty_the_queue() {
        let mut m = ModernUiState::new(false);
        let mut q = vec!["first".to_string(), "bad sfz".to_string()];
        m.toast_load_errors(&mut q, 1.0);
        assert_eq!(
            m.active_toast(1.5),
            Some("Error: first | Error: bad sfz"),
            "two errors in one frame must both show"
        );
        assert!(q.is_empty());
        m.toast = None;
        m.toast_load_errors(&mut q, 2.0);
        assert_eq!(m.active_toast(2.1), None, "an empty queue toasts nothing");
    }

    #[test]
    fn layout_mode_auto_switches_inline_stacked_and_compact() {
        assert_eq!(LayoutMode::Auto.effective(1720.0), EffectiveLayout::Inline);
        assert_eq!(LayoutMode::Auto.effective(1280.0), EffectiveLayout::Stacked);
        assert_eq!(LayoutMode::Auto.effective(760.0), EffectiveLayout::Compact);
        assert_eq!(LayoutMode::Inline.effective(760.0), EffectiveLayout::Inline);
    }

    #[test]
    fn first_launch_opens_setup_wizard_only_without_firmware_config() {
        assert!(ModernUiState::new(false).setup_wizard_open);
        assert!(!ModernUiState::new(true).setup_wizard_open);
    }

    #[test]
    fn favorites_and_user_preset_creation_work() {
        let mut s = ModernUiState::new(true);
        assert!(s.toggle_favorite("A:14"));
        assert!(s.is_favorite("A:14"));
        assert!(!s.toggle_favorite("A:14"));

        s.save_name = "Warm Split".into();
        s.dirty = true;
        let id = s.save_new_user_preset([8, 8, 8, 0, 0, 0, 0, 0, 0], 0.6, 0.25);
        assert_eq!(id, "U:01");
        assert!(!s.dirty);
        assert_eq!(s.user_presets.len(), 1);
        assert_eq!(s.user_presets[0].name, "Warm Split");
    }

    #[test]
    fn user_preset_overwrite_edit_and_remove_work() {
        let mut s = ModernUiState::new(true);
        s.save_name = "Init Program".into();
        s.save_bank = "User Library".into();
        s.save_category = "Split / Layer".into();
        let id = s.save_new_user_preset([8, 0, 0, 0, 0, 0, 0, 0, 0], 0.5, 0.2);
        assert_eq!(id, "U:01");
        s.toggle_favorite(&id);
        s.browser_selected = Some(id.clone());

        // Open save modal for existing preset pre-fills fields and sets target id
        s.open_save_modal_for_current(&id, "Init Program");
        assert_eq!(s.save_target_id.as_deref(), Some("U:01"));
        assert_eq!(s.save_name, "Init Program");

        // Overwrite in-place updates name, category, notes, and sound params without creating U:02
        s.save_name = "Gospel B3".into();
        s.save_category = "B3 Organ".into();
        s.save_notes = "Leslie fast".into();
        s.dirty = true;
        let updated = s.overwrite_user_preset("U:01", [8, 8, 8, 8, 0, 0, 0, 0, 8], 0.85, 0.4);
        assert_eq!(updated.as_deref(), Some("Gospel B3"));
        assert!(!s.dirty);
        assert_eq!(s.user_presets.len(), 1);
        assert_eq!(s.user_presets[0].id, "U:01");
        assert_eq!(s.user_presets[0].name, "Gospel B3");
        assert_eq!(s.user_presets[0].category, "B3 Organ");
        assert_eq!(s.user_presets[0].notes, "Leslie fast");
        assert_eq!(s.user_presets[0].drawbars, [8, 8, 8, 8, 0, 0, 0, 0, 8]);
        assert!((s.user_presets[0].synth_cutoff - 0.85).abs() < 1e-6);

        // Removing clears preset, favorite, browser_selected, and save_target_id
        let removed = s.remove_user_preset("U:01").expect("removed");
        assert_eq!(removed.name, "Gospel B3");
        assert!(s.user_presets.is_empty());
        assert!(!s.is_favorite("U:01"));
        assert!(s.browser_selected.is_none());
        assert!(s.save_target_id.is_none());
    }

    #[test]
    fn editing_inactive_user_preset_preserves_saved_sound_and_save_updates_selection() {
        let mut s = ModernUiState::new(true);
        s.save_name = "First".into();
        let id1 = s.save_new_user_preset([8, 8, 0, 0, 0, 0, 0, 0, 0], 0.4, 0.1);
        assert_eq!(s.browser_selected.as_deref(), Some("U:01"));

        s.save_name = "Second".into();
        let id2 = s.save_new_user_preset([0, 0, 8, 8, 0, 0, 0, 0, 0], 0.9, 0.7);
        assert_eq!(id2, "U:02");
        assert_eq!(s.browser_selected.as_deref(), Some("U:02"));

        // Editing inactive U:01 defaults save_overwrite_sound to false and preserves its sound
        s.open_save_modal_for_target(&id1, "Second", false);
        assert_eq!(s.save_target_id.as_deref(), Some("U:01"));
        assert!(!s.save_overwrite_sound);
        s.save_name = "First Renamed".into();
        s.save_notes = "Kept sound".into();
        assert_eq!(
            s.update_user_preset_metadata(&id1).as_deref(),
            Some("First Renamed")
        );
        let u1 = s.find_user_preset(&id1).expect("U:01 exists");
        assert_eq!(u1.name, "First Renamed");
        assert_eq!(u1.drawbars, [8, 8, 0, 0, 0, 0, 0, 0, 0]);
        assert!((u1.synth_cutoff - 0.4).abs() < 1e-6);
    }

    #[test]
    fn start_file_pick_keeps_an_active_dialog_without_replacing_it() {
        let (_hold_tx, hold_rx) = crossbeam_channel::unbounded::<()>();
        let mut s = ModernUiState::new(true);
        let first = PendingPick::spawn_with(move || {
            let _ = hold_rx.recv();
            None
        })
        .expect("worker thread");
        s.pending_pick = Some((PickTarget::Firmware, first));
        assert!(s.is_file_pick_open());

        s.start_file_pick(PickTarget::PrimaryBank);
        let (target, pick) = s.pending_pick.as_ref().expect("still pending");
        assert_eq!(*target, PickTarget::Firmware);
        assert_eq!(pick.poll(), crate::file_picker::PickPoll::Pending);
    }
}
