//! In-app updater of the desktop app (`docs/specs/app-updater.md`). Only `nd-matrix-1` creates an
//! [`Updater`]; the DAW plugin never checks or installs.

mod fetch;
mod install;
mod release;
mod settings;
mod updater;
mod view;

pub use fetch::{Curl, Fetch};
pub use install::Install;
pub use release::{Release, Version};
pub use settings::UpdateSettings;
pub use updater::Updater;

/// Set to anything to stop the automatic check (packagers, managed machines).
pub const NO_CHECK_ENV: &str = "NS4_NO_UPDATE_CHECK";

/// Where the updater is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Nothing newer is known.
    Idle,
    Checking,
    UpToDate,
    Available(Version),
    Downloading(Version),
    /// The installer is running or the file is replaced. `quit` asks the app to close.
    Applied {
        quit: bool,
    },
    /// The download or the install of this version failed; it is still on offer.
    InstallFailed(Version, String),
    /// A check failed and no newer version is known.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_install_still_names_its_version() {
        let v = Version::parse("0.2.0").expect("version");
        assert_ne!(State::InstallFailed(v, "x".into()), State::Available(v));
        assert_eq!(NO_CHECK_ENV, "NS4_NO_UPDATE_CHECK");
    }
}
