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
    pub bend_range_st: u8,
    pub aftertouch: f32,
    pub keybed_collapsed: bool,

    // Morph / Scene / Live / Transpose
    pub morph_assign_source: Option<u8>,
    pub scene_ii: bool,
    pub live_mode: bool,
    pub live_slot: u8,
    pub transpose: i8,
    pub bpm: f32,
    pub daw_sync: bool,
    pub pedal_tap: bool,

    // Per-section strip state (zones, sustain, pitch stick, aux kb) + Piano/FX/Synth extras
    pub organ_zones: u8,
    pub organ_sus: bool,
    pub organ_pb: bool,
    pub organ_aux: bool,
    pub piano_zones: u8,
    pub piano_sus: bool,
    pub piano_pb: bool,
    pub piano_aux: bool,
    pub piano_soft_rel: bool,
    pub piano_dyn_comp: u8,
    pub piano_unison: u8,
    pub synth_zones: u8,
    pub synth_sus: bool,
    pub synth_pb: bool,
    pub synth_aux: bool,

    // Synth Env / LFO / Arp extras
    pub arp_steps: [bool; 16],
    pub arp_run: bool,
    pub arp_kb_sync: bool,
    pub arp_mst_clk: bool,
    pub arp_range_oct: u8,
    pub arp_mode_idx: usize,
    pub osc_env_amt: f32,
    pub mod_atk: f32,
    pub mod_dec: f32,
    pub mod_rel: f32,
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
    pub fx_mod1_var: bool,
    pub fx_mod2_var: bool,
    pub fx_dly_pp: bool,
    pub fx_dly_ana: bool,
    pub fx_amp_var: bool,
    pub fx_enabled: bool,
    pub fx_comp_on: bool,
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
            bend_range_st: 2,
            aftertouch: 0.0,
            keybed_collapsed: false,
            morph_assign_source: None,
            scene_ii: false,
            live_mode: false,
            live_slot: 0,
            transpose: 0,
            bpm: 120.0,
            daw_sync: true,
            pedal_tap: false,
            organ_zones: 0b1110,
            organ_sus: true,
            organ_pb: false,
            organ_aux: false,
            piano_zones: 0b1111,
            piano_sus: true,
            piano_pb: false,
            piano_aux: false,
            piano_soft_rel: true,
            piano_dyn_comp: 1,
            piano_unison: 0,
            synth_zones: 0b0011,
            synth_sus: true,
            synth_pb: true,
            synth_aux: false,
            arp_steps: [
                true, false, true, false, true, true, false, true, true, false, true, false, true,
                true, true, false,
            ],
            arp_run: false,
            arp_kb_sync: true,
            arp_mst_clk: true,
            arp_range_oct: 2,
            arp_mode_idx: 0,
            osc_env_amt: 0.18,
            mod_atk: 0.08,
            mod_dec: 0.50,
            mod_rel: 0.35,
            mod_to_pitch: false,
            lfo_shape_idx: 0,
            lfo_dest_idx: 0,
            lfo_rate: 0.42,
            lfo_amt: 0.22,
            lfo_sync: true,
            synth_kb_hold: false,
            synth_vibrato_idx: 1,
            synth_priority_idx: 0,
            fx_mod1_var: false,
            fx_mod2_var: false,
            fx_dly_pp: true,
            fx_dly_ana: false,
            fx_amp_var: false,
            fx_enabled: true,
            fx_comp_on: false,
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
            last_program_entry: None,
            toast: None,
            pending_pick: None,
            persist_paths: true,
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

    pub fn show_toast(&mut self, msg: impl Into<String>, now_secs: f64) {
        self.toast = Some((msg.into(), now_secs + 2.4));
    }

    pub fn active_toast(&self, now_secs: f64) -> Option<&str> {
        self.toast
            .as_ref()
            .and_then(|(m, until)| (now_secs < *until).then_some(m.as_str()))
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
        self.dirty = false;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
