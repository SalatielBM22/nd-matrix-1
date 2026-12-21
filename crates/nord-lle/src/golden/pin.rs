//! The pin file: the digests a scenario produced when it was last accepted.
//!
//! Derived data, never committed: it lives in the git-ignored `.reference/golden/` (override with
//! `NS4_LLE_GOLDEN`) and is written by `lle_golden --write` (see `docs/research/golden-audio.md`).
//! One line per record, sorted, so a diff of two pin files reads:
//!
//! ```text
//! # comment
//! <scenario>@<ticks> images <16 hex>                 FNV-1a of the image bytes the run loaded
//! <scenario>@<ticks> state <16 hex>                  LleEngine::digest() at the end
//! <scenario>@<ticks> <stream> hash=... frames=... nonfinite=... peak=... first=...
//! ```
//! `<stream>` is a chip name (`pno1`, `fx2`, ...) or `host`.

use super::digest::StreamDigest;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Environment variable naming the pin file.
pub const PIN_ENV: &str = "NS4_LLE_GOLDEN";

/// What one scenario produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScenarioPin {
    /// Fingerprint of the firmware images that were loaded.
    pub images: u64,
    /// `LleEngine::digest()` at the end of the run.
    pub state: u64,
    /// One digest per chip output and `host`.
    pub streams: BTreeMap<String, StreamDigest>,
}

/// Every pinned scenario, keyed `name@ticks`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins(pub BTreeMap<String, ScenarioPin>);

/// The key of a scenario run for `ticks` ticks.
pub fn key(name: &str, ticks: u64) -> String {
    format!("{name}@{ticks}")
}

/// The key of a scenario run for `ticks` ticks at `velocity`. The default velocity (100) keeps
/// the legacy `name@ticks` key so existing pins stay valid; any other velocity gets `:v{velocity}`
/// so different velocities never collide or overwrite each other in the same pin file.
pub fn key_with_velocity(name: &str, ticks: u64, velocity: u8) -> String {
    if velocity == super::scenario::DEFAULT_VELOCITY {
        key(name, ticks)
    } else {
        format!("{name}@{ticks}:v{velocity}")
    }
}

/// `$NS4_LLE_GOLDEN`, else `<workspace>/.reference/golden/lle-golden.txt`.
pub fn default_path() -> PathBuf {
    std::env::var_os(PIN_ENV).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.reference/golden/lle-golden.txt"),
        PathBuf::from,
    )
}

impl Pins {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut m: BTreeMap<String, ScenarioPin> = BTreeMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |e: String| format!("line {}: {e}", n + 1);
            let mut it = line.splitn(3, ' ');
            let (k, what, rest) = (it.next(), it.next(), it.next().unwrap_or(""));
            let (Some(k), Some(what)) = (k, what) else {
                return Err(at(format!("expected `<key> <what> ...`: {line:?}")));
            };
            let hex = |s: &str| u64::from_str_radix(s.trim(), 16).map_err(|e| at(e.to_string()));
            let p = m.entry(k.to_string()).or_default();
            match what {
                "images" => p.images = hex(rest)?,
                "state" => p.state = hex(rest)?,
                stream => {
                    let d = StreamDigest::parse(rest).map_err(at)?;
                    if p.streams.insert(stream.to_string(), d).is_some() {
                        return Err(at(format!("{k} {stream} twice")));
                    }
                }
            }
        }
        Ok(Self(m))
    }

    pub fn render(&self, header: &str) -> String {
        let mut s = String::new();
        for l in header.lines() {
            s.push_str(&format!("# {l}\n"));
        }
        for (k, p) in &self.0 {
            s.push_str(&format!(
                "{k} images {:016x}\n{k} state {:016x}\n",
                p.images, p.state
            ));
            for (name, d) in &p.streams {
                s.push_str(&format!("{k} {name} {}\n", d.text()));
            }
        }
        s
    }

    /// Reads `path`; `Ok(None)` when it does not exist.
    pub fn load(path: &std::path::Path) -> Result<Option<Self>, String> {
        match std::fs::read_to_string(path) {
            Ok(t) => Self::parse(&t)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Writes the file, creating its directory.
    pub fn save(&self, path: &std::path::Path, header: &str) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(path, self.render(header)).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// What differs between a pinned run and a fresh one; empty when equal. A change of `images`
/// is named first: then the firmware changed, not the engine.
pub fn diff(want: &ScenarioPin, got: &ScenarioPin) -> Vec<String> {
    let mut out = Vec::new();
    if want.images != got.images {
        out.push(format!(
            "images {:016x} pinned, {:016x} loaded: another firmware, regenerate the pins",
            want.images, got.images
        ));
    }
    for (name, w) in &want.streams {
        match got.streams.get(name) {
            None => out.push(format!("{name}: pinned, not produced")),
            Some(g) if g != w => out.push(format!(
                "{name}: pinned {}\n    got    {}",
                w.text(),
                g.text()
            )),
            Some(_) => {}
        }
    }
    for name in got
        .streams
        .keys()
        .filter(|n| !want.streams.contains_key(*n))
    {
        out.push(format!("{name}: produced, not pinned"));
    }
    if want.state != got.state {
        out.push(format!(
            "state {:016x} pinned, {:016x} got",
            want.state, got.state
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(seed: f32) -> ScenarioPin {
        let mut d = StreamDigest::default();
        d.add(&[[seed, -seed]]);
        ScenarioPin {
            images: 7,
            state: 9,
            streams: [("host".to_string(), d), ("pno1".to_string(), d)].into(),
        }
    }

    #[test]
    fn a_pin_file_round_trips_through_text_and_disk() {
        let pins = Pins(
            [
                (key("idle", 400), pin(0.5)),
                (key("pno-key", 400), pin(0.25)),
            ]
            .into(),
        );
        let text = pins.render("line one\nline two");
        assert!(text.starts_with("# line one\n# line two\n"));
        assert_eq!(Pins::parse(&text), Ok(pins.clone()));
        let dir = std::env::temp_dir().join(format!("nord_lle_pin_{}", std::process::id()));
        let f = dir.join("sub/pins.txt");
        pins.save(&f, "h").unwrap();
        let back = Pins::load(&f).unwrap();
        let none = Pins::load(&dir.join("absent.txt")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((back, none), (Some(pins), None));
    }

    #[test]
    fn bad_files_are_errors_with_a_line_number() {
        for bad in [
            "idle@1",
            "idle@1 images zz",
            "idle@1 host hash=1",
            "idle@1 host hash=0 frames=0 nonfinite=0 peak=0 first=-\nidle@1 host hash=0 frames=0 nonfinite=0 peak=0 first=-",
        ] {
            let e = Pins::parse(bad).unwrap_err();
            assert!(e.starts_with("line "), "{bad:?}: {e}");
        }
        assert_eq!(Pins::parse("# only a comment\n\n"), Ok(Pins::default()));
    }

    #[test]
    fn diff_names_what_changed_and_blames_the_firmware_first() {
        assert!(diff(&pin(0.5), &pin(0.5)).is_empty());
        let mut got = pin(0.5);
        got.streams.get_mut("pno1").unwrap().hash ^= 1;
        got.streams.remove("host");
        got.streams.insert("sy".into(), StreamDigest::default());
        got.state = 1;
        got.images = 8;
        let d = diff(&pin(0.5), &got);
        assert!(d[0].contains("another firmware"), "{d:?}");
        assert!(d
            .iter()
            .any(|l| l.starts_with("host: pinned, not produced")));
        assert!(d.iter().any(|l| l.starts_with("pno1: pinned hash=")));
        assert!(d.iter().any(|l| l.starts_with("sy: produced, not pinned")));
        assert!(d.last().unwrap().starts_with("state "));
    }

    #[test]
    fn the_default_path_is_under_the_git_ignored_reference_dir() {
        if std::env::var_os(PIN_ENV).is_none() {
            assert!(default_path()
                .to_string_lossy()
                .contains(".reference/golden/"));
        }
    }

    #[test]
    fn key_with_velocity_keeps_default_and_isolates_other_velocities() {
        assert_eq!(key_with_velocity("smp-key", 6000, 100), "smp-key@6000");
        assert_eq!(key_with_velocity("smp-key", 6000, 32), "smp-key@6000:v32");
        assert_ne!(
            key_with_velocity("smp-key", 6000, 32),
            key_with_velocity("smp-key", 6000, 64)
        );
        let pins = Pins(
            [
                (key_with_velocity("smp-key", 6000, 100), pin(0.5)),
                (key_with_velocity("smp-key", 6000, 32), pin(0.25)),
            ]
            .into(),
        );
        let parsed = Pins::parse(&pins.render("h")).unwrap();
        assert_eq!(parsed.0.len(), 2);
        assert_eq!(parsed, pins);
    }
}
