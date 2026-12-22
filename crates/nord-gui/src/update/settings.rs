//! `update.json` next to the other settings: the on/off switch, the last check and the version
//! the user dismissed (`docs/specs/app-updater.md`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// ASSUMED: one automatic check a day is often enough for a release every few days and stays far
/// below GitHub's unauthenticated limit of 60 requests an hour.
pub const CHECK_INTERVAL_S: u64 = 24 * 60 * 60;

fn on() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateSettings {
    #[serde(default = "on")]
    pub auto_check: bool,
    /// Unix time of the last successful check.
    #[serde(default)]
    pub last_check: u64,
    /// Version found by that check, so the notice survives a restart between checks.
    #[serde(default)]
    pub latest: Option<String>,
    #[serde(default)]
    pub dismissed: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            last_check: 0,
            latest: None,
            dismissed: None,
        }
    }
}

impl UpdateSettings {
    pub fn default_path() -> Option<PathBuf> {
        nord_core::user_config::default_config_path()
            .and_then(|p| p.parent().map(|d| d.join("update.json")))
    }

    /// A missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Errors are ignored: losing these settings only means one more check.
    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    /// Whether the automatic check should run at `now` (Unix seconds).
    pub fn check_due(&self, now: u64) -> bool {
        self.auto_check && now.abs_diff(self.last_check) >= CHECK_INTERVAL_S
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_default_to_checking() {
        let dir = std::env::temp_dir().join(format!("nd-update-set-{}", std::process::id()));
        let path = dir.join("update.json");
        assert_eq!(UpdateSettings::load(&path), UpdateSettings::default());
        let saved = UpdateSettings {
            auto_check: false,
            last_check: 7,
            latest: Some("0.2.0".into()),
            dismissed: Some("0.2.0".into()),
        };
        saved.save(&path);
        assert_eq!(UpdateSettings::load(&path), saved);
        std::fs::write(&path, b"{}").expect("write");
        assert!(UpdateSettings::load(&path).auto_check);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_check_is_due_once_a_day_unless_switched_off() {
        let mut s = UpdateSettings {
            last_check: CHECK_INTERVAL_S * 10,
            ..Default::default()
        };
        assert!(!s.check_due(s.last_check + CHECK_INTERVAL_S - 1));
        assert!(s.check_due(s.last_check + CHECK_INTERVAL_S));
        assert!(s.check_due(0), "a clock set back does not stop the checks");
        s.auto_check = false;
        assert!(!s.check_due(u64::MAX));
    }
}
