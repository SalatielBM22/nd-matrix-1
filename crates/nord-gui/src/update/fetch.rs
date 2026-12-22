//! HTTPS through the operating system's `curl`, and the verified download
//! (`docs/specs/app-updater.md`).

use super::release::{listed_sha256, Release};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The network, so tests can supply their own answers.
pub trait Fetch {
    /// The body of `url` as text.
    fn text(&self, url: &str) -> Result<String, String>;
    /// Saves the body of `url` to `dest`.
    fn file(&self, url: &str, dest: &Path) -> Result<(), String>;
}

/// `curl`, shipped with Windows 10 and later, macOS and most Linux desktops. It follows the
/// system proxy and certificate store and adds no TLS crate to the binary.
pub struct Curl;

impl Curl {
    fn command(url: &str) -> Command {
        #[cfg(windows)]
        let mut command = {
            use std::os::windows::process::CommandExt;
            // the full path, so a curl.exe lying next to the app is never run
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let mut c = Command::new(PathBuf::from(root).join("System32").join("curl.exe"));
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            c
        };
        #[cfg(not(windows))]
        let mut command = Command::new("curl");
        command.args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "--user-agent",
            "nd-matrix-1-updater",
        ]);
        command.arg("--url").arg(url);
        command
    }

    fn run(mut command: Command) -> Result<Vec<u8>, String> {
        let out = command
            .output()
            .map_err(|e| format!("could not run curl: {e}"))?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(format!(
                "download failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

impl Fetch for Curl {
    fn text(&self, url: &str) -> Result<String, String> {
        let body = Self::run(Self::command(url))?;
        String::from_utf8(body).map_err(|_| "the answer is not text".into())
    }

    fn file(&self, url: &str, dest: &Path) -> Result<(), String> {
        let mut command = Self::command(url);
        command.arg("--output").arg(dest);
        Self::run(command).map(drop)
    }
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Downloads asset `name` of `release` into `dir` and returns it only if its digest matches the
/// release's `SHA256SUMS.txt`; anything else is deleted.
pub fn download_verified(
    net: &impl Fetch,
    release: &Release,
    name: &str,
    dir: &Path,
) -> Result<PathBuf, String> {
    let missing = |what: &str| format!("release {} has no {what}", release.version);
    let asset = release.asset(name).ok_or_else(|| missing(name))?;
    let sums = release
        .asset("SHA256SUMS.txt")
        .ok_or_else(|| missing("SHA256SUMS.txt"))?;
    let expected = listed_sha256(&net.text(&sums.url)?, name)
        .ok_or_else(|| missing(&format!("checksum for {name}")))?;
    // `name` was built by `Install::asset_name` and matched an asset: it has no path separator
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let dest = dir.join(name);
    let checked = net.file(&asset.url, &dest).and_then(|()| {
        let actual = sha256_file(&dest).map_err(|e| format!("cannot read the download: {e}"))?;
        if actual == expected {
            Ok(())
        } else {
            Err("the download does not match its checksum".into())
        }
    });
    match checked {
        Ok(()) => Ok(dest),
        Err(e) => {
            let _ = std::fs::remove_file(&dest);
            Err(e)
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::update::release::{Asset, Version};

    /// Serves fixed bytes by URL.
    pub(in crate::update) struct FakeNet(pub Vec<(String, Vec<u8>)>);

    impl FakeNet {
        fn get(&self, url: &str) -> Result<&[u8], String> {
            self.0
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, b)| b.as_slice())
                .ok_or_else(|| format!("404 {url}"))
        }
    }

    impl Fetch for FakeNet {
        fn text(&self, url: &str) -> Result<String, String> {
            self.get(url)
                .map(|b| String::from_utf8_lossy(b).into_owned())
        }

        fn file(&self, url: &str, dest: &Path) -> Result<(), String> {
            std::fs::write(dest, self.get(url)?).map_err(|e| e.to_string())
        }
    }

    /// SHA-256 of `abc` (FIPS 180-2 test vector).
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn only_a_matching_download_is_kept() {
        let asset = |n: &str| Asset {
            name: n.into(),
            url: n.into(),
        };
        let release = Release {
            version: Version::parse("0.2.0").expect("version"),
            assets: vec![asset("app"), asset("SHA256SUMS.txt")],
        };
        let dir = std::env::temp_dir().join(format!("nd-update-dl-{}", std::process::id()));
        let serve = |body: &[u8]| {
            FakeNet(vec![
                ("app".into(), body.to_vec()),
                (
                    "SHA256SUMS.txt".into(),
                    format!("{ABC}  app\n").into_bytes(),
                ),
            ])
        };
        let good = download_verified(&serve(b"abc"), &release, "app", &dir).expect("verified");
        assert_eq!(std::fs::read(&good).expect("read"), b"abc");
        let bad = download_verified(&serve(b"abd"), &release, "app", &dir).unwrap_err();
        assert!(bad.contains("checksum"), "{bad}");
        assert!(!dir.join("app").exists(), "a bad download is deleted");
        assert!(download_verified(&serve(b"abc"), &release, "other", &dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn curl_is_limited_to_https_and_the_url_is_never_an_option() {
        let command = Curl::command("-x");
        let args: Vec<_> = command.get_args().collect();
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert_eq!(&args[args.len() - 2..], ["--url", "-x"]);
        assert!(Curl.text("http://127.0.0.1:9/").is_err(), "http is refused");
    }
}
