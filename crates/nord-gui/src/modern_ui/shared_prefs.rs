//! `modern_ui.json` as shared by the standalone app and the plugin editor (issue #767): the
//! plugin writes only the fields it changed, and the app keeps the plugin's own fields.

use super::persist::{load_from, sanitize_window_size, save_to, snapshot, ModernUiPrefs};
use super::state::ModernUiState;
use std::path::Path;

/// A viewport coordinate in egui points as window logical pixels.
///
/// egui reports the window rects divided by the zoom factor (the text size), while the window is
/// created at zoom 1: saving points made the window shrink or grow on every launch.
pub fn window_logical(points: [f32; 2], zoom: f32) -> [f32; 2] {
    [points[0] * zoom, points[1] * zoom]
}

/// Read-modify-write of `path`. Only a missing file starts from the app defaults (not `Default`,
/// which turns auto-load off). An unreadable or corrupt file is left alone: overwriting it would
/// erase the user's favorites and presets.
fn update(path: &Path, edit: impl FnOnce(&mut ModernUiPrefs)) -> Result<(), String> {
    let mut prefs = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            snapshot(&ModernUiState::new(true), None)
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    edit(&mut prefs);
    save_to(path, &prefs)
}

/// Writes the plugin editor's preferences that differ between `old` and `new`.
///
/// The library path (`config.json`), the app's window and audio device are not touched.
pub fn store_changes(path: &Path, old: &ModernUiPrefs, new: &ModernUiPrefs) -> Result<(), String> {
    update(path, |file| {
        macro_rules! take_changed {
            ($($field:ident),+) => {$(
                if old.$field != new.$field {
                    file.$field = new.$field.clone();
                }
            )+};
        }
        take_changed!(
            layout,
            ui_scale,
            light_mode,
            extra_library_paths,
            auto_load_banks,
            favorites,
            user_presets,
            next_user_seq
        );
    })
}

/// The saved plugin editor window size, if it is a usable one.
pub fn stored_plugin_window(path: &Path) -> Option<(u32, u32)> {
    let [w, h] = load_from(path)?.plugin_window_size?;
    sanitize_window_size(Some([w as f32, h as f32]))?;
    Some((w, h))
}

/// Saves the plugin editor window size.
pub fn store_plugin_window(path: &Path, (w, h): (u32, u32)) -> Result<(), String> {
    update(path, |file| file.plugin_window_size = Some([w, h]))
}

/// The standalone app's save on exit: everything in `prefs`, keeping the plugin's window size.
pub fn save_app_prefs(path: &Path, mut prefs: ModernUiPrefs) -> Result<(), String> {
    prefs.plugin_window_size = load_from(path).and_then(|p| p.plugin_window_size);
    save_to(path, &prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!("ndm1-shared-{name}-{}", std::process::id()))
            .join("modern_ui.json")
    }

    #[test]
    fn window_points_scale_back_by_the_zoom() {
        assert_eq!(window_logical([1000.0, 720.0], 1.25), [1250.0, 900.0]);
    }

    #[test]
    fn only_changed_fields_are_written() {
        let path = temp("changes");
        let mut app = ModernUiState::new(true);
        app.toggle_favorite("A:14");
        app.window_size = Some([1440.0, 920.0]);
        save_to(&path, &snapshot(&app, None)).unwrap();

        let old = snapshot(&ModernUiState::new(true), None);
        let mut new = old.clone();
        new.light_mode = true;
        new.ui_scale = 1.16;
        store_changes(&path, &old, &new).unwrap();
        let file = load_from(&path).unwrap();
        assert!(file.light_mode);
        assert_eq!(file.ui_scale, 1.16);
        assert_eq!(file.favorites, vec!["A:14".to_string()]);
        assert_eq!(file.window_size, Some([1440.0, 920.0]));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn plugin_window_survives_the_app_save() {
        let path = temp("window");
        assert_eq!(stored_plugin_window(&path), None);
        store_plugin_window(&path, (1500, 940)).unwrap();
        assert!(load_from(&path).unwrap().auto_load_banks);
        save_app_prefs(&path, snapshot(&ModernUiState::new(true), None)).unwrap();
        assert_eq!(stored_plugin_window(&path), Some((1500, 940)));
        store_plugin_window(&path, (10, 10)).unwrap();
        assert_eq!(stored_plugin_window(&path), None, "unusable size ignored");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_corrupt_file_is_never_overwritten() {
        let path = temp("corrupt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert!(store_plugin_window(&path, (1500, 940)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
