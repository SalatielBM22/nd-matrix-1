//! Real-file OS update test matrix (`NS4_OS_UPDATES`, `NS4_OS_UPDATE_166`, `NS4_OS_UPDATE_168`).

use std::path::{Path, PathBuf};

/// Supported firmware container `(os_version, fnv1a64(container))` pairs.
///
/// VERIFIED: `docs/research/os-version-agnostic-loading.md` s1.
pub(crate) const SUPPORTED_CONTAINERS: [(u32, u64); 2] =
    [(166, 0x5fd7_5f19_5e36_71be), (168, 0x61eb_4b85_d225_b702)];

/// Validate `path` as one of [`SUPPORTED_CONTAINERS`] and return its OS version.
/// Panics if the file cannot be read or its container FNV is not in the table, so a wrong file
/// fails the test rather than being silently skipped.
pub(crate) fn check_container_fnv(container: &[u8], path: &Path) -> u32 {
    let fnv = crate::firmware_setting::fnv1a64(container);
    SUPPORTED_CONTAINERS
        .iter()
        .find(|&&(_, h)| h == fnv)
        .map(|&(v, _)| v)
        .unwrap_or_else(|| {
            panic!(
                "{}: unexpected firmware container fnv1a64 {fnv:016x} (expected one of v1.66/v1.68)",
                path.display()
            )
        })
}

pub(crate) fn verified_container_version(path: &Path) -> u32 {
    let raw = crate::os_update::read_capped(path)
        .unwrap_or_else(|e| panic!("{}: failed to read update file: {e}", path.display()));
    let container = crate::os_update::extract_firmware_container(&raw)
        .unwrap_or_else(|e| panic!("{}: failed to extract container: {e}", path.display()));
    check_container_fnv(&container, path)
}

fn collect_update_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for var in ["NS4_OS_UPDATE_166", "NS4_OS_UPDATE_168"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                paths.push(PathBuf::from(trimmed));
            }
        }
    }
    if let Ok(dir) = std::env::var("NS4_OS_UPDATES") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                let mut entries: Vec<PathBuf> = std::fs::read_dir(&p)
                    .unwrap_or_else(|e| panic!("{}: read_dir failed: {e}", p.display()))
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|e| e.is_file())
                    .collect();
                entries.sort();
                paths.extend(entries);
            } else {
                paths.push(p);
            }
        }
    }
    paths
}

/// Run `f(os_version, path)` for every OS update file configured via `NS4_OS_UPDATES` or
/// `NS4_OS_UPDATE_166` / `NS4_OS_UPDATE_168`. Prints `skipped: no file` and returns early when
/// none are set; panics if a configured file is unreadable or not a supported container.
pub(crate) fn for_each_update(mut f: impl FnMut(u32, &Path)) {
    let paths = collect_update_paths();
    if paths.is_empty() {
        eprintln!("skipped: no file (set NS4_OS_UPDATES or NS4_OS_UPDATE_166/_168)");
        return;
    }
    for path in paths {
        let ver = verified_container_version(&path);
        f(ver, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "unexpected firmware container")]
    fn wrong_container_fails_instead_of_being_skipped() {
        check_container_fnv(b"wrong container", Path::new("wrong.bin"));
    }

    #[test]
    fn matrix_checks_every_configured_update_file() {
        for_each_update(|ver, path| {
            let code = crate::dsp_image::bank0_code(path).expect("bank0_code");
            let pno = crate::dsp_image::image_of(&code, crate::dsp_image::PNO).expect("PNO");
            assert_eq!(
                crate::firmware_setting::fnv1a64(pno),
                0x93a9_0987_406b_56b3,
                "v1.{} PNO mismatch",
                ver % 100
            );
        });
    }
}
