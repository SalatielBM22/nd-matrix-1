//! In-app updater of the desktop app (`docs/specs/app-updater.md`). Only `nd-matrix-1` creates an
//! [`Updater`]; the DAW plugin never checks or installs.

mod fetch;
mod install;
mod release;
mod settings;
mod view;

use crossbeam_channel::{unbounded, Receiver, Sender, TryRecvError};
use std::path::PathBuf;

pub use fetch::{Curl, Fetch};
pub use install::Install;
pub use release::{Release, Version};
pub use settings::UpdateSettings;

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
    Failed(String),
}

enum Message {
    Checked(Result<Release, String>),
    Applied(Result<bool, String>),
}

pub struct Updater {
    current: Version,
    install: Install,
    settings: UpdateSettings,
    settings_path: Option<PathBuf>,
    release: Option<Release>,
    state: State,
    pending: Option<Receiver<Message>>,
    /// Woken when a worker thread has an answer (the app repaints only on change, D462).
    ctx: egui::Context,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Updater {
    /// The updater of this process. Starts the daily check unless switched off.
    pub fn start(ctx: egui::Context) -> Self {
        let mut updater = Self::new(
            env!("CARGO_PKG_VERSION"),
            Install::detect(),
            UpdateSettings::default_path(),
            ctx,
        );
        let disabled = std::env::var_os(NO_CHECK_ENV).is_some();
        if !disabled && updater.settings.check_due(now()) {
            updater.check(Curl);
        }
        updater
    }

    pub fn new(
        current: &str,
        install: Install,
        settings_path: Option<PathBuf>,
        ctx: egui::Context,
    ) -> Self {
        let current = Version::parse(current).expect("the crate version is MAJOR.MINOR.PATCH");
        let settings = settings_path
            .as_deref()
            .map(UpdateSettings::load)
            .unwrap_or_default();
        let state = settings
            .latest
            .as_deref()
            .and_then(Version::parse)
            .filter(|v| *v > current && settings.auto_check)
            .map_or(State::Idle, State::Available);
        Self {
            current,
            install,
            settings,
            settings_path,
            release: None,
            state,
            pending: None,
            ctx,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    fn save(&self) {
        if let Some(path) = &self.settings_path {
            self.settings.save(path);
        }
    }

    pub fn set_auto_check(&mut self, on: bool) {
        self.settings.auto_check = on;
        self.save();
    }

    /// Hides the notice for the version on offer; the settings keep showing it.
    pub fn dismiss(&mut self) {
        if let State::Available(v) = self.state {
            self.settings.dismissed = Some(v.to_string());
            self.save();
        } else {
            self.state = State::Idle;
        }
    }

    fn spawn(&mut self, work: impl FnOnce() -> Message + Send + 'static) -> bool {
        let (tx, rx): (Sender<Message>, _) = unbounded();
        let ctx = self.ctx.clone();
        let started = std::thread::Builder::new()
            .name("updater".into())
            .spawn(move || {
                let _ = tx.send(work());
                ctx.request_repaint();
            });
        match started {
            Ok(_) => self.pending = Some(rx),
            Err(e) => self.state = State::Failed(format!("could not start: {e}")),
        }
        self.pending.is_some()
    }

    /// Asks for the latest release on a worker thread.
    pub fn check(&mut self, net: impl Fetch + Send + 'static) {
        if self.pending.is_some() {
            return;
        }
        let started = self.spawn(move || {
            Message::Checked(
                net.text(&release::latest_url())
                    .and_then(|j| Release::from_json(&j)),
            )
        });
        if started {
            self.state = State::Checking;
        }
    }

    /// Downloads, verifies and applies the release on offer. A notice restored from the settings
    /// has no release data yet, so it is fetched first.
    pub fn update(&mut self, net: impl Fetch + Send + 'static) {
        let State::Available(version) = self.state else {
            return;
        };
        if self.install == Install::Manual || self.pending.is_some() {
            return;
        }
        let known = self.release.clone().filter(|r| r.version == version);
        let install = self.install.clone();
        let dir = self
            .settings_path
            .as_deref()
            .and_then(|p| p.parent())
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("updates");
        let started = self.spawn(move || {
            let release = known.map_or_else(
                || {
                    net.text(&release::latest_url())
                        .and_then(|j| Release::from_json(&j))
                },
                Ok,
            );
            Message::Applied(release.and_then(|r| {
                // a restored notice may be older than the release now on offer: take the newest
                let name = install
                    .asset_name(r.version)
                    .filter(|_| r.version >= version)
                    .ok_or("that release is no longer available")?;
                install.apply(&fetch::download_verified(&net, &r, &name, &dir)?)
            }))
        });
        if started {
            self.state = State::Downloading(version);
        }
    }

    /// Takes a finished worker's answer; call once per frame.
    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else {
            return;
        };
        let message = match rx.try_recv() {
            Ok(m) => m,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.state = State::Failed("the update stopped unexpectedly".into());
                return;
            }
        };
        self.pending = None;
        self.state = match message {
            Message::Checked(Ok(release)) => {
                let version = release.version;
                self.settings.last_check = now();
                self.settings.latest = Some(version.to_string());
                self.save();
                self.release = Some(release);
                if version > self.current {
                    State::Available(version)
                } else {
                    State::UpToDate
                }
            }
            Message::Applied(Ok(quit)) => State::Applied { quit },
            Message::Checked(Err(e)) | Message::Applied(Err(e)) => State::Failed(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::fetch::tests::FakeNet;
    use super::*;

    fn latest(tag: &str) -> FakeNet {
        FakeNet(vec![(
            release::latest_url(),
            format!(r#"{{"tag_name":"{tag}","assets":[]}}"#).into_bytes(),
        )])
    }

    fn finish(updater: &mut Updater) {
        for _ in 0..500 {
            updater.poll();
            if updater.pending.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the worker did not answer");
    }

    fn updater(install: Install, path: Option<PathBuf>) -> Updater {
        Updater::new("0.1.0", install, path, egui::Context::default())
    }

    #[test]
    fn a_newer_release_is_offered_and_remembered() {
        let dir = std::env::temp_dir().join(format!("nd-updater-{}", std::process::id()));
        let path = dir.join("update.json");
        let newer = Version::parse("0.2.0").expect("version");

        let mut u = updater(Install::Manual, Some(path.clone()));
        assert_eq!(u.state(), &State::Idle);
        u.check(latest("v0.2.0"));
        assert_eq!(u.state(), &State::Checking);
        finish(&mut u);
        assert_eq!(u.state(), &State::Available(newer));
        u.update(latest("v0.2.0"));
        assert_eq!(u.state(), &State::Available(newer), "updated by hand");

        let mut again = updater(Install::Manual, Some(path.clone()));
        assert_eq!(again.state(), &State::Available(newer), "without a request");
        again.dismiss();
        assert_eq!(
            UpdateSettings::load(&path).dismissed.as_deref(),
            Some("0.2.0")
        );
        again.set_auto_check(false);
        assert_eq!(updater(Install::Manual, Some(path)).state(), &State::Idle);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_old_release_and_a_failed_request_are_reported() {
        let mut u = updater(Install::Manual, None);
        u.check(latest("v0.1.0"));
        finish(&mut u);
        assert_eq!(u.state(), &State::UpToDate);
        u.check(FakeNet(vec![]));
        finish(&mut u);
        assert!(matches!(u.state(), State::Failed(e) if e.contains("404")));
        u.dismiss();
        assert_eq!(u.state(), &State::Idle);
    }

    #[test]
    fn a_stale_notice_updates_to_the_newest_release() {
        let mut u = updater(Install::WindowsSetup, None);
        u.state = State::Available(Version::parse("0.2.0").expect("version"));
        u.update(latest("v0.3.0"));
        finish(&mut u);
        let State::Failed(e) = u.state() else {
            panic!("{:?}", u.state());
        };
        assert!(e.contains("v0.3.0-windows"), "{e}");
    }

    #[test]
    fn a_release_without_the_installer_fails_without_running_anything() {
        let mut u = updater(Install::WindowsSetup, None);
        u.check(latest("v0.2.0"));
        finish(&mut u);
        u.update(latest("v0.2.0"));
        assert!(matches!(u.state(), State::Downloading(_)));
        finish(&mut u);
        assert!(matches!(u.state(), State::Failed(e) if e.contains("setup.exe")));
    }
}
