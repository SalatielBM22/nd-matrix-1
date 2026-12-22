//! Release metadata: version order, the latest-release JSON and `SHA256SUMS.txt`
//! (`docs/specs/app-updater.md`).

/// VERIFIED: the GitHub repository that publishes releases = `.github/workflows/release.yml` and
/// `APP_URL` in `tools/release_installers.py`, checked by `gh repo view`.
pub const REPO: &str = "ymatrix1/nd-matrix-1";

/// URL of the newest release that is neither a draft nor a pre-release.
pub fn latest_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// The page a user downloads from by hand.
pub fn releases_page() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

/// `MAJOR.MINOR.PATCH`, ordered; a pre-release sorts before its final version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
    is_final: bool,
}

impl Version {
    /// Parses `0.1.2`, `v0.1.2` or `v0.1.2-rc.1`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let mut next = || {
            let part = parts.next()?;
            part.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| part.parse::<u32>().ok())
                .flatten()
        };
        let (major, minor, patch) = (next()?, next()?, next()?);
        parts.next().is_none().then_some(Self {
            major,
            minor,
            patch,
            is_final: pre.is_none(),
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// One downloadable file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub assets: Vec<Asset>,
}

impl Release {
    /// Reads the GitHub "latest release" response. Assets hosted anywhere but this repository's
    /// release downloads are ignored.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("unreadable release data: {e}"))?;
        let tag = value["tag_name"]
            .as_str()
            .ok_or("release data has no tag")?;
        let version = Version::parse(tag).ok_or_else(|| format!("unknown release tag '{tag}'"))?;
        let prefix = format!("https://github.com/{REPO}/releases/download/");
        let assets = value["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let name = a["name"].as_str()?;
                let url = a["browser_download_url"].as_str()?;
                url.starts_with(&prefix).then(|| Asset {
                    name: name.to_string(),
                    url: url.to_string(),
                })
            })
            .collect();
        Ok(Self { version, assets })
    }

    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// The digest `SHA256SUMS.txt` (`sha256sum` format) lists for `name`, in lower case.
pub fn listed_sha256(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (digest, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| digest.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).expect(text)
    }

    #[test]
    fn versions_order_numerically_and_pre_releases_come_first() {
        assert!(v("v0.1.10") > v("0.1.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.2.0-rc.1") < v("0.2.0"));
        assert!(v("0.2.0-rc.1") > v("0.1.14"));
        assert_eq!(v("v0.1.14").to_string(), "0.1.14");
        for bad in ["", "1.2", "1.2.3.4", "a.b.c", "+1.2.3", "1.2.x"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_assets_of_this_repository_are_kept() {
        let json = format!(
            r#"{{"tag_name":"v0.2.0","assets":[
                {{"name":"a","browser_download_url":"https://github.com/{REPO}/releases/download/v0.2.0/a"}},
                {{"name":"b","browser_download_url":"https://example.com/b"}},
                {{"name":"c"}}]}}"#
        );
        let release = Release::from_json(&json).expect("parses");
        assert_eq!(release.version, v("0.2.0"));
        assert_eq!(release.assets.len(), 1);
        assert!(release.asset("a").is_some() && release.asset("b").is_none());
        assert!(Release::from_json("{}").is_err());
        assert!(Release::from_json("not json").is_err());
        assert!(Release::from_json(r#"{"tag_name":"nightly"}"#).is_err());
    }

    #[test]
    fn the_checksum_is_looked_up_by_exact_file_name() {
        let digest = "A".repeat(64);
        let sums = format!("{digest}  app.exe\nshort  other\n{digest} *bin.pkg\n");
        assert_eq!(listed_sha256(&sums, "app.exe"), Some("a".repeat(64)));
        assert_eq!(listed_sha256(&sums, "bin.pkg"), Some("a".repeat(64)));
        assert_eq!(listed_sha256(&sums, "app"), None);
        assert_eq!(listed_sha256(&sums, "other"), None, "not a sha256");
        assert!(latest_url().ends_with("/releases/latest"));
        assert!(releases_page().contains(REPO));
    }
}
