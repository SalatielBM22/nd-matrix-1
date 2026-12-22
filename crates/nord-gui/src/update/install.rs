//! Which file updates this installation, and how it is applied (`docs/specs/app-updater.md`).

use super::release::Version;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How this copy of the app was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Installed by the Windows `-setup.exe` (Inno Setup).
    WindowsSetup,
    /// Running from the installed macOS app bundle.
    MacApp,
    /// Running as an AppImage at this path.
    AppImage(PathBuf),
    /// Portable archive, `.deb` or a source build: the user updates by hand.
    Manual,
}

impl Install {
    /// Looks at the running executable. `APPIMAGE` and `APPDIR` are set by the AppImage runtime.
    pub fn detect() -> Self {
        let exe = std::env::current_exe().unwrap_or_default();
        Self::classify(
            std::env::consts::OS,
            &exe,
            appimage_of(
                &exe,
                std::env::var_os("APPIMAGE"),
                std::env::var_os("APPDIR"),
            ),
            |p| p.is_file(),
        )
    }

    fn classify(
        os: &str,
        exe: &Path,
        appimage: Option<PathBuf>,
        is_file: impl Fn(&Path) -> bool,
    ) -> Self {
        match os {
            // ASSUMED: Inno Setup writes its uninstaller as unins000.exe in {app} and portable
            // zips have none; an installed copy of a real setup.exe would confirm it.
            "windows"
                if exe
                    .parent()
                    .is_some_and(|d| is_file(&d.join("unins000.exe"))) =>
            {
                Self::WindowsSetup
            }
            "macos" if exe.starts_with("/Applications/") => Self::MacApp,
            "linux" => match appimage {
                Some(p) if is_file(&p) => Self::AppImage(p),
                _ => Self::Manual,
            },
            _ => Self::Manual,
        }
    }

    /// Release asset that updates this installation. VERIFIED: names = the patterns in
    /// `tools/release_installers.py`, checked by `asset_names_match_the_published_release`.
    pub fn asset_name(&self, version: Version) -> Option<String> {
        match self {
            Self::WindowsSetup => Some(format!("nd-matrix-1-v{version}-windows-x86_64-setup.exe")),
            Self::MacApp => Some(format!("nd-matrix-1-v{version}-macos-arm64.pkg")),
            Self::AppImage(_) => Some(format!("nd-matrix-1-{version}-x86_64.AppImage")),
            Self::Manual => None,
        }
    }

    /// Applies the verified `download`. Returns whether the app has to quit so that the
    /// installer can replace its files.
    pub fn apply(&self, download: &Path) -> Result<bool, String> {
        let failed = |e: std::io::Error| format!("could not start the update: {e}");
        match self {
            Self::WindowsSetup => {
                Command::new(download).spawn().map_err(failed)?;
                Ok(true)
            }
            Self::MacApp => {
                Command::new("/usr/bin/open")
                    .arg(download)
                    .spawn()
                    .map_err(failed)?;
                Ok(true)
            }
            Self::AppImage(current) => {
                replace_file(download, current).map_err(failed)?;
                let _ = std::fs::remove_file(download);
                Ok(false)
            }
            Self::Manual => Err("this installation is updated by hand".into()),
        }
    }
}

/// The AppImage this process runs from. Both variables are inherited by child processes, so a
/// copy started by another AppImage sees that application's values: they count only when the
/// executable is inside `APPDIR`, the mount of the image.
fn appimage_of(
    exe: &Path,
    appimage: Option<OsString>,
    appdir: Option<OsString>,
) -> Option<PathBuf> {
    let appdir = PathBuf::from(appdir?);
    let ours = !appdir.as_os_str().is_empty() && exe.starts_with(&appdir);
    ours.then_some(appimage).flatten().map(PathBuf::from)
}

/// Puts `new` in place of `current` with one rename, so a failure leaves the old file whole.
fn replace_file(new: &Path, current: &Path) -> std::io::Result<()> {
    let mut staged = current.as_os_str().to_owned();
    staged.push(".update");
    let staged = PathBuf::from(staged);
    let done = std::fs::copy(new, &staged)
        .and_then(|_| make_executable(&staged))
        .and_then(|()| std::fs::rename(&staged, current));
    if done.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    done
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_installation_is_recognised() {
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        let exe = Path::new("/opt/x/nd-matrix-1");
        let image = Some(PathBuf::from("/home/u/a.AppImage"));
        assert_eq!(
            Install::classify("windows", exe, None, yes),
            Install::WindowsSetup
        );
        assert_eq!(Install::classify("windows", exe, None, no), Install::Manual);
        let bundled = Path::new("/Applications/ND Matrix 1.app/Contents/MacOS/nd-matrix-1");
        assert_eq!(
            Install::classify("macos", bundled, None, no),
            Install::MacApp
        );
        assert_eq!(Install::classify("macos", exe, None, no), Install::Manual);
        assert_eq!(
            Install::classify("linux", exe, image.clone(), yes),
            Install::AppImage(PathBuf::from("/home/u/a.AppImage"))
        );
        assert_eq!(Install::classify("linux", exe, image, no), Install::Manual);
        assert_eq!(Install::classify("linux", exe, None, yes), Install::Manual);
        let _ = Install::detect();
    }

    #[test]
    fn asset_names_match_the_published_release() {
        let v = Version::parse("0.1.14").expect("version");
        let name = |i: Install| i.asset_name(v);
        assert_eq!(
            name(Install::WindowsSetup).as_deref(),
            Some("nd-matrix-1-v0.1.14-windows-x86_64-setup.exe")
        );
        assert_eq!(
            name(Install::MacApp).as_deref(),
            Some("nd-matrix-1-v0.1.14-macos-arm64.pkg")
        );
        assert_eq!(
            name(Install::AppImage(PathBuf::new())).as_deref(),
            Some("nd-matrix-1-0.1.14-x86_64.AppImage")
        );
        assert_eq!(name(Install::Manual), None);
        let script = include_str!("../../../../tools/release_installers.py");
        for pattern in [
            "nd-matrix-1-{label}-{platform.name}-setup",
            "nd-matrix-1-{label}-{platform.name}.pkg",
            "nd-matrix-1-{_strip_v(label)}-{arch}.AppImage",
            super::super::release::REPO,
        ] {
            assert!(script.contains(pattern), "{pattern}");
        }
    }

    #[test]
    fn another_applications_appimage_variables_are_ignored() {
        let ours = Path::new("/tmp/.mount_nd/usr/bin/nd-matrix-1");
        let image = Some(OsString::from("/home/u/other.AppImage"));
        let mount = |m: &str| Some(OsString::from(m));
        let at = |exe: &Path, dir| appimage_of(exe, image.clone(), dir);
        assert!(at(ours, mount("/tmp/.mount_nd")).is_some());
        assert_eq!(at(ours, mount("/tmp/.mount_other")), None);
        assert_eq!(at(Path::new("/usr/bin/nd-matrix-1"), mount("")), None);
        assert_eq!(at(ours, None), None);
    }

    #[test]
    fn an_appimage_is_replaced_in_place() {
        let dir = std::env::temp_dir().join(format!("nd-update-apply-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let (new, current) = (dir.join("new"), dir.join("app.AppImage"));
        std::fs::write(&new, b"new").expect("write");
        std::fs::write(&current, b"old").expect("write");
        let install = Install::AppImage(current.clone());
        assert_eq!(install.apply(&new), Ok(false));
        assert_eq!(std::fs::read(&current).expect("read"), b"new");
        assert!(!new.exists(), "the download is removed");
        assert!(install.apply(&dir.join("missing")).is_err());
        assert_eq!(std::fs::read(&current).expect("read"), b"new");
        assert!(!dir.join("app.AppImage.update").exists());
        assert!(Install::Manual.apply(&new).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
