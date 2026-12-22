//! One unpack of the OS update file for all the loaders of one set-up.
//!
//! Each firmware table and stage loads on its own, and each load reads, unpacks and decompresses
//! the file. While a [`Hold`] lives, the last result is kept and handed out again; it is dropped
//! with the last hold, so the bytes do not stay in memory (D22). Setup time only.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// `bank0_CODE` and the container OS version.
type Unpacked = (Vec<u8>, Option<u32>);

struct State {
    holds: usize,
    last: Option<(PathBuf, Arc<Unpacked>)>,
}

pub struct ReadShare(Mutex<State>);

/// Keeps the reads of a [`ReadShare`] while it lives.
#[must_use]
pub struct Hold<'a>(&'a ReadShare);

impl ReadShare {
    pub const fn new() -> Self {
        Self(Mutex::new(State {
            holds: 0,
            last: None,
        }))
    }

    pub fn hold(&self) -> Hold<'_> {
        if let Ok(mut s) = self.0.lock() {
            s.holds += 1;
        }
        Hold(self)
    }

    /// The result of `load` for `path`: kept while a hold lives, else loaded at every call. A
    /// failed load is not kept.
    pub fn get(
        &self,
        path: &Path,
        load: impl FnOnce() -> Result<Unpacked, String>,
    ) -> Result<Unpacked, String> {
        let Ok(mut s) = self.0.lock() else {
            return load();
        };
        if s.holds == 0 {
            drop(s);
            return load();
        }
        if let Some((p, r)) = s.last.as_ref() {
            if p == path {
                return Ok(Unpacked::clone(r));
            }
        }
        let r = Arc::new(load()?);
        s.last = Some((path.to_path_buf(), r.clone()));
        Ok(Unpacked::clone(&r))
    }
}

impl Default for ReadShare {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if let Ok(mut s) = (self.0).0.lock() {
            s.holds -= 1;
            if s.holds == 0 {
                s.last = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn counted<'a>(calls: &'a Cell<u8>) -> impl Fn() -> Result<Unpacked, String> + 'a {
        move || {
            calls.set(calls.get() + 1);
            Ok((vec![calls.get()], Some(166)))
        }
    }

    #[test]
    fn without_a_hold_every_call_loads() {
        let (share, calls) = (ReadShare::new(), Cell::new(0));
        let p = Path::new("a.exe");
        share.get(p, counted(&calls)).unwrap();
        share.get(p, counted(&calls)).unwrap();
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn a_hold_keeps_one_result_per_path_until_the_last_one_drops() {
        let (share, calls) = (ReadShare::new(), Cell::new(0));
        let (a, b) = (Path::new("a.exe"), Path::new("b.exe"));
        let outer = share.hold();
        let inner = share.hold();
        assert_eq!(share.get(a, counted(&calls)).unwrap().0, [1]);
        drop(inner);
        assert_eq!(share.get(a, counted(&calls)).unwrap().0, [1], "kept");
        assert_eq!(share.get(b, counted(&calls)).unwrap().0, [2], "other path");
        drop(outer);
        assert_eq!(share.get(b, counted(&calls)).unwrap().0, [3], "dropped");
    }

    #[test]
    fn a_failed_load_is_not_kept() {
        let (share, calls) = (ReadShare::new(), Cell::new(0));
        let p = Path::new("a.exe");
        let _hold = share.hold();
        assert!(share.get(p, || Err("bad".into())).is_err());
        assert_eq!(share.get(p, counted(&calls)).unwrap().0, [1]);
    }
}
