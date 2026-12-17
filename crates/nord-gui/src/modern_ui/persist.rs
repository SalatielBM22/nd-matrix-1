//! Disk persistence for ND Matrix 1 Modern UI preferences:
//! Favorites, User Presets, responsive LayoutMode, and per-app Audio Output Device (#739).

use super::state::{LayoutMode, ModernUiState, UserPresetEntry};
use crate::audio::audio_devices::AudioDeviceChoice;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredPreset {
    id: String,
    name: String,
    bank: String,
    category: String,
    notes: String,
    drawbars: [u8; 9],
    synth_cutoff: f32,
    synth_res: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ModernUiPrefs {
    pub layout: String,
    pub use_classic_panel: bool,
    pub audio_output_device: Option<String>,
    pub favorites: Vec<String>,
    pub user_presets: Vec<StoredPreset>,
    pub next_user_seq: u32,
}

/// Companion JSON path (`modern_ui.json`) next to `nord_core::user_config::default_config_path()`.
pub fn default_prefs_path() -> Option<PathBuf> {
    nord_core::user_config::default_config_path()
        .and_then(|p| p.parent().map(|d| d.join("modern_ui.json")))
}

fn layout_to_str(m: LayoutMode) -> &'static str {
    match m {
        LayoutMode::Auto => "auto",
        LayoutMode::Inline => "inline",
        LayoutMode::Stacked => "stacked",
        LayoutMode::Compact => "compact",
    }
}

fn layout_from_str(s: &str) -> LayoutMode {
    match s {
        "inline" => LayoutMode::Inline,
        "stacked" => LayoutMode::Stacked,
        "compact" => LayoutMode::Compact,
        _ => LayoutMode::Auto,
    }
}

/// Captures persistable preferences from live `ModernUiState` and optional audio device name.
pub fn snapshot(modern: &ModernUiState, audio_device: Option<String>) -> ModernUiPrefs {
    let mut favorites: Vec<String> = modern.favorites.iter().cloned().collect();
    favorites.sort();
    let user_presets = modern
        .user_presets
        .iter()
        .map(|p| StoredPreset {
            id: p.id.clone(),
            name: p.name.clone(),
            bank: p.bank.clone(),
            category: p.category.clone(),
            notes: p.notes.clone(),
            drawbars: p.drawbars,
            synth_cutoff: p.synth_cutoff,
            synth_res: p.synth_res,
        })
        .collect();
    ModernUiPrefs {
        layout: layout_to_str(modern.layout).to_string(),
        use_classic_panel: modern.use_classic_panel,
        audio_output_device: audio_device,
        favorites,
        user_presets,
        next_user_seq: modern.next_user_seq.max(1),
    }
}

/// Applies loaded preferences into `ModernUiState` and returns the saved `AudioDeviceChoice`.
pub fn apply(prefs: &ModernUiPrefs, modern: &mut ModernUiState) -> AudioDeviceChoice {
    modern.layout = layout_from_str(&prefs.layout);
    modern.use_classic_panel = prefs.use_classic_panel;
    modern.favorites = prefs.favorites.iter().cloned().collect();
    modern.user_presets = prefs
        .user_presets
        .iter()
        .map(|p| UserPresetEntry {
            id: p.id.clone(),
            name: p.name.clone(),
            bank: p.bank.clone(),
            category: p.category.clone(),
            notes: p.notes.clone(),
            drawbars: p.drawbars,
            synth_cutoff: p.synth_cutoff,
            synth_res: p.synth_res,
        })
        .collect();
    modern.next_user_seq = prefs.next_user_seq.max(1);
    match &prefs.audio_output_device {
        Some(name) if !name.trim().is_empty() => AudioDeviceChoice::Named(name.clone()),
        _ => AudioDeviceChoice::SystemDefault,
    }
}

/// Loads `ModernUiPrefs` from `path`, returning `None` if absent or unreadable.
pub fn load_from(path: &Path) -> Option<ModernUiPrefs> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Saves `ModernUiPrefs` to `path` (creating parent directories if needed).
pub fn save_to(path: &Path, prefs: &ModernUiPrefs) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_favorites_presets_layout_and_audio_device() {
        let mut s = ModernUiState::new(true);
        s.layout = LayoutMode::Stacked;
        s.toggle_favorite("A:14");
        s.save_name = "Studio Grand".into();
        s.save_new_user_preset([8, 8, 8, 0, 0, 0, 0, 0, 0], 0.55, 0.3);

        let path = std::env::temp_dir()
            .join(format!("ndm1-persist-test-{}", std::process::id()))
            .join("modern_ui.json");
        let prefs = snapshot(&s, Some("BlackHole 2ch".into()));
        save_to(&path, &prefs).expect("save prefs");
        let loaded = load_from(&path).expect("load prefs");
        assert_eq!(loaded, prefs);

        let mut restored = ModernUiState::new(true);
        let choice = apply(&loaded, &mut restored);
        assert_eq!(restored.layout, LayoutMode::Stacked);
        assert!(restored.is_favorite("A:14"));
        assert_eq!(restored.user_presets.len(), 1);
        assert_eq!(restored.user_presets[0].name, "Studio Grand");
        assert_eq!(choice, AudioDeviceChoice::Named("BlackHole 2ch".into()));

        let _ = std::fs::remove_file(&path);
    }
}
