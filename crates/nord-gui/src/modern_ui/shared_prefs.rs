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

/// Read-modify-write of `path` under a lock shared by every process. Only a missing file starts
/// from the app defaults (not `Default`, which turns auto-load off). An unreadable or corrupt
/// file is left alone: overwriting it would erase the user's favorites and presets.
fn update(path: &Path, edit: impl FnOnce(&mut ModernUiPrefs)) -> Result<ModernUiPrefs, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let lock = std::fs::File::create(path.with_extension("lock")).map_err(fail)?;
    lock.lock().map_err(fail)?; // released when `lock` is dropped
    let mut prefs = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            snapshot(&ModernUiState::new(true), None)
        }
        Err(e) => return Err(fail(e)),
    };
    edit(&mut prefs);
    save_to(path, &prefs)?;
    Ok(prefs)
}

/// Preset ids the merge had to change, as `(the writer's, the file's)`.
pub type Renumbered = Vec<(String, String)>;

/// Applies what changed from `old` to `new` to `file`, keeping what others wrote meanwhile:
/// favorites and user presets merge entry by entry, and a preset id stays unique.
fn merge(file: &mut ModernUiPrefs, old: &ModernUiPrefs, new: &ModernUiPrefs) -> Renumbered {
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
        auto_load_banks
    );

    file.next_user_seq = file.next_user_seq.max(new.next_user_seq);
    for gone in &old.user_presets {
        if !new.user_presets.iter().any(|p| p.id == gone.id) {
            file.user_presets.retain(|p| p != gone);
        }
    }
    let mut renumbered = Renumbered::new();
    // Newest first, as the app lists them.
    for preset in new.user_presets.iter().rev() {
        match old.user_presets.iter().find(|p| p.id == preset.id) {
            Some(before) if before == preset => {}
            // Two edits of one preset: the later one wins.
            Some(_) => match file.user_presets.iter_mut().find(|p| p.id == preset.id) {
                Some(slot) => *slot = preset.clone(),
                None => file.user_presets.insert(0, preset.clone()),
            },
            None if file.user_presets.contains(preset) => {}
            None => {
                let mut added = preset.clone();
                // Two instances number their presets alike.
                if file.user_presets.iter().any(|p| p.id == added.id) {
                    added.id = format!("U:{:02}", file.next_user_seq);
                    file.next_user_seq += 1;
                    renumbered.push((preset.id.clone(), added.id.clone()));
                }
                file.user_presets.insert(0, added);
            }
        }
    }

    file.favorites
        .retain(|f| new.favorites.contains(f) || !old.favorites.contains(f));
    for f in &new.favorites {
        if !old.favorites.contains(f) {
            let f = renumbered
                .iter()
                .find(|(was, _)| was == f)
                .map_or(f, |(_, now)| now);
            if !file.favorites.contains(f) {
                file.favorites.push(f.clone());
            }
        }
    }
    file.favorites.sort();
    renumbered
}

/// Writes the plugin editor's preferences that differ between `old` and `new`, and returns the
/// merged file with the preset ids it changed.
///
/// The library path (`config.json`), the app's window and audio device are not touched.
pub fn store_changes(
    path: &Path,
    old: &ModernUiPrefs,
    new: &ModernUiPrefs,
) -> Result<(ModernUiPrefs, Renumbered), String> {
    let mut renumbered = Renumbered::new();
    let merged = update(path, |file| renumbered = merge(file, old, new))?;
    Ok((merged, renumbered))
}

/// The saved plugin editor window size, if it is a usable one.
pub fn stored_plugin_window(path: &Path) -> Option<(u32, u32)> {
    let [w, h] = load_from(path)?.plugin_window_size?;
    sanitize_window_size(Some([w as f32, h as f32]))?;
    Some((w, h))
}

/// Saves the plugin editor window size.
pub fn store_plugin_window(path: &Path, (w, h): (u32, u32)) -> Result<(), String> {
    update(path, |file| file.plugin_window_size = Some([w, h])).map(drop)
}

/// The standalone app's save on exit: its own fields as they are, the shared ones merged with
/// what changed since it loaded `old`. A corrupt file is replaced.
pub fn save_app_prefs(path: &Path, old: &ModernUiPrefs, new: ModernUiPrefs) -> Result<(), String> {
    let merged = update(path, |file| {
        let _ = merge(file, old, &new);
        file.window_size = new.window_size;
        file.window_pos = new.window_pos;
        file.firmware_path = new.firmware_path.clone();
        file.library_path = new.library_path.clone();
        file.last_program_entry = new.last_program_entry.clone();
        file.audio_output_device = new.audio_output_device.clone();
    });
    match merged {
        Ok(_) => Ok(()),
        Err(_) => save_to(path, &new),
    }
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
        let app = snapshot(&ModernUiState::new(true), None);
        save_app_prefs(&path, &app, app.clone()).unwrap();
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

    #[test]
    fn two_writers_keep_each_others_favorites_and_presets() {
        let path = temp("merge");
        let start = snapshot(&ModernUiState::new(true), None);
        let writer = |name: &str, favorite: &str| {
            let mut s = ModernUiState::new(true);
            s.save_name = name.into();
            s.save_new_user_preset([8; 9], 0.5, 0.2);
            s.toggle_favorite(favorite);
            snapshot(&s, None)
        };
        let first = writer("One", "A:11");
        store_changes(&path, &start, &first).unwrap();
        let (merged, _) = store_changes(&path, &start, &writer("Two", "A:12")).unwrap();
        assert_eq!(merged.favorites, vec!["A:11", "A:12"]);
        assert_eq!(merged.user_presets.len(), 2);
        assert_ne!(merged.user_presets[0].id, merged.user_presets[1].id);

        // The app, open since before both, exits without having changed them.
        save_app_prefs(&path, &start, start.clone()).unwrap();
        assert_eq!(load_from(&path).unwrap().user_presets.len(), 2);

        // Removing is still a removal.
        let (removed, _) = store_changes(&path, &first, &start).unwrap();
        assert_eq!(removed.favorites, vec!["A:12"]);
        assert_eq!(removed.user_presets.len(), 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn colliding_and_conflicting_presets_keep_one_of_each_id() {
        let path = temp("collide");
        let start = snapshot(&ModernUiState::new(true), None);
        let writer = |name: &str| {
            let mut s = ModernUiState::new(true);
            s.save_name = name.into();
            let id = s.save_new_user_preset([8; 9], 0.5, 0.2);
            s.toggle_favorite(&id);
            snapshot(&s, None)
        };
        store_changes(&path, &start, &writer("One")).unwrap();
        let (merged, renumbered) = store_changes(&path, &start, &writer("Two")).unwrap();
        assert_eq!(renumbered, vec![("U:01".into(), "U:02".into())]);
        assert_eq!(merged.favorites, vec!["U:01", "U:02"], "the star follows");

        // Both edit U:01 from the same starting point: one preset remains, the later edit.
        let base = writer("One");
        let edit = |name: &str| {
            let mut new = base.clone();
            new.user_presets[0].category = name.into();
            new
        };
        store_changes(&path, &base, &edit("first")).unwrap();
        let (merged, _) = store_changes(&path, &base, &edit("second")).unwrap();
        let mut ids: Vec<&str> = merged.user_presets.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["U:01", "U:02"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
