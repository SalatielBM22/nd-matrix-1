//! Which library file an instance opens (D264).

use super::{Identity, LibraryStatus};
use std::path::{Path, PathBuf};

/// Which file an instance opens and what to tell the user. Pure over its inputs.
///
/// * `env`: `NS4_LIBRARY` / `none` already resolved (`Some(None)` = disabled).
/// * `project`: the path and identity saved with the project.
/// * `user`: the library of the user's `config.json`.
pub fn resolve(
    env: Option<Option<PathBuf>>,
    project: Option<(&Path, Option<Identity>)>,
    user: Option<&Path>,
) -> (Option<PathBuf>, LibraryStatus) {
    if let Some(forced) = env {
        let status = if forced.is_some() {
            LibraryStatus::Ready
        } else {
            LibraryStatus::NoLibrary
        };
        return (forced, status);
    }
    // A damaged blob can hold an empty path: it names nothing, so the user's library applies.
    let project = project.filter(|(p, _)| !p.as_os_str().is_empty());
    let Some((saved, identity)) = project else {
        return (
            user.map(Path::to_path_buf),
            user.map_or(LibraryStatus::NoLibrary, |_| LibraryStatus::Ready),
        );
    };
    if saved.is_file() {
        let changed = identity.is_some_and(|i| Identity::of(saved) != Some(i));
        let status = if changed {
            LibraryStatus::Changed
        } else {
            LibraryStatus::Ready
        };
        return (Some(saved.to_path_buf()), status);
    }
    // The saved path is gone (another volume name, an unmounted disk). The user's own library
    // stands in only when it is the same file, never another library's A:11.
    if let Some(u) = user.filter(|u| u.is_file()) {
        let same_name = u.file_name() == saved.file_name();
        let same_file = identity.map(|i| Identity::of(u) == Some(i));
        let from = || saved.display().to_string();
        match (same_file, same_name) {
            (Some(true), _) | (None, true) => {
                return (Some(u.to_path_buf()), LibraryStatus::Relocated(from()));
            }
            // The same name with other content: the user's file stands in, flagged as changed.
            (Some(false), true) => return (Some(u.to_path_buf()), LibraryStatus::Changed),
            _ => {}
        }
    }
    (
        Some(saved.to_path_buf()),
        LibraryStatus::Missing(saved.display().to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto_library::support::two_program_backup;

    #[test]
    fn a_found_file_is_ready_and_a_replaced_one_is_reported_changed() {
        let f = two_program_backup("res-found");
        let id = Identity::of(&f);
        let (p, s) = resolve(None, Some((&f, id)), None);
        assert_eq!((p.as_deref(), s), (Some(f.as_path()), LibraryStatus::Ready));
        std::fs::write(&f, b"another library").unwrap();
        let (_, s) = resolve(None, Some((&f, id)), None);
        let _ = std::fs::remove_file(&f);
        assert_eq!(s, LibraryStatus::Changed);
    }

    #[test]
    fn a_missing_path_keeps_the_path_and_says_so() {
        let gone = Path::new("/Volumes/Nord/Factory.ns4b");
        let (p, s) = resolve(None, Some((gone, None)), None);
        assert_eq!(p.as_deref(), Some(gone), "the worker keeps retrying it");
        assert_eq!(s, LibraryStatus::Missing(gone.display().to_string()));
        assert!(s
            .message()
            .unwrap()
            .starts_with("library not found: /Volumes/Nord/Factory.ns4b"));
    }

    #[test]
    fn the_same_file_at_the_users_library_stands_in_for_a_moved_volume() {
        let f = two_program_backup("res-moved");
        let name = f.file_name().unwrap().to_owned();
        let gone = Path::new("/Volumes/Old").join(&name);
        let (p, s) = resolve(None, Some((&gone, None)), Some(&f));
        assert_eq!(p.as_deref(), Some(f.as_path()));
        assert_eq!(s, LibraryStatus::Relocated(gone.display().to_string()));
        // Another file name with another identity is never substituted.
        let other = Path::new("/Volumes/Old/Other.ns4b");
        let (p, s) = resolve(
            None,
            Some((
                other,
                Some(Identity {
                    size: 1,
                    head_hash: 2,
                }),
            )),
            Some(&f),
        );
        let _ = std::fs::remove_file(&f);
        assert_eq!(p.as_deref(), Some(other));
        assert!(matches!(s, LibraryStatus::Missing(_)));
    }

    #[test]
    fn the_same_name_with_other_content_is_changed_and_an_empty_path_is_ignored() {
        let f = two_program_backup("res-samename");
        let gone = Path::new("/Volumes/Old").join(f.file_name().unwrap());
        let other = Some(Identity {
            size: 1,
            head_hash: 2,
        });
        let (p, s) = resolve(None, Some((&gone, other)), Some(&f));
        assert_eq!(
            (p.as_deref(), s),
            (Some(f.as_path()), LibraryStatus::Changed)
        );
        let (p, s) = resolve(None, Some((Path::new(""), None)), Some(&f));
        let _ = std::fs::remove_file(&f);
        assert_eq!((p.as_deref(), s), (Some(f.as_path()), LibraryStatus::Ready));
    }

    #[test]
    fn nothing_saved_follows_the_users_library_and_the_environment_wins() {
        let user = Path::new("/u/lib.ns4b");
        assert_eq!(resolve(None, None, Some(user)).0.as_deref(), Some(user));
        assert_eq!(resolve(None, None, None), (None, LibraryStatus::NoLibrary));
        let env = Some(Some(PathBuf::from("/e.ns4b")));
        let proj = Some((Path::new("/p.ns4b"), None));
        assert_eq!(
            resolve(env, proj, Some(user)).0,
            Some(PathBuf::from("/e.ns4b"))
        );
        assert_eq!(
            resolve(Some(None), proj, Some(user)).0,
            None,
            "NS4_LIBRARY=none"
        );
    }
}
