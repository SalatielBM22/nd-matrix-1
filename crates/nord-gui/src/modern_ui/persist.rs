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

fn default_ui_scale() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ModernUiPrefs {
    pub layout: String,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default)]
    pub light_mode: bool,
    #[serde(default)]
    pub window_size: Option<[f32; 2]>,
    #[serde(default)]
    pub window_pos: Option<[f32; 2]>,
    #[serde(default)]
    pub firmware_path: Option<String>,
    #[serde(default)]
    pub library_path: Option<String>,
    #[serde(default)]
    pub extra_library_paths: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_load_banks: bool,
    #[serde(default)]
    pub last_program_entry: Option<String>,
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

/// Sanitizes a saved window size so corrupted or tiny/minimized dimensions never break launch.
pub fn sanitize_window_size(size: Option<[f32; 2]>) -> Option<[f32; 2]> {
    let [w, h] = size?;
    if !w.is_finite() || !h.is_finite() || w < 720.0 || h < 520.0 || w > 7680.0 || h > 4320.0 {
        return None;
    }
    Some([w, h])
}

/// Sanitizes a saved window position so off-screen screenshot/minimized coordinates are ignored.
pub fn sanitize_window_pos(pos: Option<[f32; 2]>) -> Option<[f32; 2]> {
    let [x, y] = pos?;
    if !x.is_finite()
        || !y.is_finite()
        || !(-4000.0..=8000.0).contains(&x)
        || !(-2000.0..=4000.0).contains(&y)
    {
        return None;
    }
    Some([x, y])
}

/// Saves a `.ns4b` Sound Bank path to the shared `nord_core::library_setting` config
/// (shared between standalone and VST3/CLAP plugin instances — Issue #767).
pub fn persist_library_path(path: &Path) {
    if let Some(cfg) = nord_core::user_config::default_config_path() {
        let _ = nord_core::library_setting::set(path, &cfg);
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
    let non_empty = |s: &str| {
        let t = s.trim().trim_matches('"');
        (!t.is_empty()).then(|| t.to_string())
    };
    ModernUiPrefs {
        layout: layout_to_str(modern.layout).to_string(),
        ui_scale: modern.ui_scale.clamp(0.85, 1.40),
        light_mode: modern.light_mode,
        window_size: sanitize_window_size(modern.window_size),
        window_pos: sanitize_window_pos(modern.window_pos),
        firmware_path: non_empty(&modern.firmware_path_input),
        library_path: non_empty(&modern.bank_path_input),
        extra_library_paths: modern
            .extra_bank_paths
            .iter()
            .filter_map(|p| non_empty(p))
            .collect(),
        auto_load_banks: modern.auto_load_banks,
        last_program_entry: modern.last_program_entry.clone(),
        audio_output_device: audio_device,
        favorites,
        user_presets,
        next_user_seq: modern.next_user_seq.max(1),
    }
}

/// Applies loaded preferences into `ModernUiState` and returns the saved `AudioDeviceChoice`.
pub fn apply(prefs: &ModernUiPrefs, modern: &mut ModernUiState) -> AudioDeviceChoice {
    modern.layout = layout_from_str(&prefs.layout);
    if prefs.ui_scale >= 0.85 && prefs.ui_scale <= 1.40 {
        modern.ui_scale = prefs.ui_scale;
    }
    modern.light_mode = prefs.light_mode;
    modern.window_size = sanitize_window_size(prefs.window_size);
    modern.window_pos = sanitize_window_pos(prefs.window_pos);
    if let Some(fw) = &prefs.firmware_path {
        if modern.firmware_path_input.is_empty() {
            modern.firmware_path_input = fw.clone();
        }
    }
    if let Some(lib) = &prefs.library_path {
        if modern.bank_path_input.is_empty() {
            modern.bank_path_input = lib.clone();
        }
    }
    modern.extra_bank_paths = prefs.extra_library_paths.clone();
    modern.auto_load_banks = prefs.auto_load_banks;
    modern.last_program_entry = prefs.last_program_entry.clone();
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

/// The saved UI scale in `path`, when the file exists and holds one in the allowed range.
///
/// The plugin editor reads only this field so it never touches favorites or user presets.
pub fn stored_ui_scale(path: &Path) -> Option<f32> {
    load_from(path)
        .map(|p| p.ui_scale)
        .filter(|s| (0.85..=1.40).contains(s))
}

/// Writes only the UI scale into `path`, keeping every other saved preference (read-modify-write).
pub fn store_ui_scale(path: &Path, scale: f32) -> Result<(), String> {
    // Only a missing file starts from the app defaults (not `Default`, which turns auto-load
    // off). An unreadable or corrupt file is left alone: overwriting it would erase the user's
    // favorites and presets.
    let mut prefs = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            snapshot(&ModernUiState::new(true), None)
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    prefs.ui_scale = scale.clamp(0.85, 1.40);
    save_to(path, &prefs)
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
        s.light_mode = true;
        s.window_size = Some([1440.0, 920.0]);
        s.window_pos = Some([120.0, 80.0]);
        s.firmware_path_input = "/tmp/NordOS.exe".into();
        s.bank_path_input = "/tmp/Factory.ns4b".into();
        s.extra_bank_paths = vec!["/tmp/WorshipPack.ns4b".into(), "/tmp/Synths.ns4b".into()];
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
        assert!(restored.light_mode);
        assert_eq!(restored.window_size, Some([1440.0, 920.0]));
        assert_eq!(restored.window_pos, Some([120.0, 80.0]));
        assert_eq!(restored.firmware_path_input, "/tmp/NordOS.exe");
        assert_eq!(restored.bank_path_input, "/tmp/Factory.ns4b");
        assert_eq!(
            restored.extra_bank_paths,
            vec!["/tmp/WorshipPack.ns4b", "/tmp/Synths.ns4b"]
        );
        assert!(restored.is_favorite("A:14"));
        assert_eq!(restored.user_presets.len(), 1);
        assert_eq!(restored.user_presets[0].name, "Studio Grand");
        assert_eq!(choice, AudioDeviceChoice::Named("BlackHole 2ch".into()));
        assert_eq!(sanitize_window_pos(Some([-32000.0, -32000.0])), None);
        assert_eq!(sanitize_window_size(Some([100.0, 100.0])), None);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ui_scale_alone_round_trips_and_keeps_other_prefs() {
        let dir = std::env::temp_dir().join(format!("ndm1-scale-test-{}", std::process::id()));
        let path = dir.join("modern_ui.json");
        assert_eq!(stored_ui_scale(&path), None, "no file, no scale");
        store_ui_scale(&path, 1.08).expect("store without a file");
        let fresh = load_from(&path).unwrap();
        assert!(fresh.auto_load_banks && fresh.next_user_seq >= 1);
        let _ = std::fs::remove_file(&path);

        let mut s = ModernUiState::new(true);
        s.toggle_favorite("A:14");
        save_to(&path, &snapshot(&s, None)).expect("save prefs");
        store_ui_scale(&path, 1.16).expect("store scale");
        assert_eq!(stored_ui_scale(&path), Some(1.16));
        assert!(load_from(&path).unwrap().favorites.contains(&"A:14".into()));

        // A corrupt file is never overwritten.
        std::fs::write(&path, "{ not json").unwrap();
        assert!(store_ui_scale(&path, 1.2).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        save_to(&path, &snapshot(&s, None)).unwrap();

        store_ui_scale(&path, 9.0).expect("store clamps");
        assert_eq!(stored_ui_scale(&path), Some(1.40));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
