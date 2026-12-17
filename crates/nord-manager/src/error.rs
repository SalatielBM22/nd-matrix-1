//! The one error type of the manager crate: what went wrong, with the file or entry involved.
//!
//! The GUI shows `Display` as is; callers match on the variant when they need to react.

use std::fmt;
use std::path::Path;

/// Why a library, plan, save or export operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    /// A file could not be read or written.
    Io { path: String, message: String },
    /// An archive or program could not be parsed or written (`context` names what).
    Format { context: String, message: String },
    /// A library has no entry with this name.
    EntryMissing { entry: String, library: String },
    /// The plan's base backup is no longer open.
    BaseNotOpen,
    /// The base backup was not read from a file, so there is nothing to copy from.
    BaseNotAFile,
    /// The library a placed program comes from was closed (`.0` names the program).
    LibraryClosed(String),
    /// An export was asked for with no program chosen.
    NothingChosen,
    /// An export holds more programs than the 8 banks of 64.
    TooManyPrograms { max: usize },
    /// Two libraries provide different bytes for the same sound archive path.
    SoundPathConflict { path: String },
    /// The chosen output file is currently open as a source library.
    DestinationIsOpen(String),
}

impl ManagerError {
    /// A file error at `path`.
    pub fn io(path: &Path, source: impl fmt::Display) -> Self {
        Self::Io {
            path: path.display().to_string(),
            message: source.to_string(),
        }
    }

    /// A format error while handling `context` (a file or entry name).
    pub fn format(context: impl Into<String>, source: impl fmt::Display) -> Self {
        Self::Format {
            context: context.into(),
            message: source.to_string(),
        }
    }
}

impl fmt::Display for ManagerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message }
            | Self::Format {
                context: path,
                message,
            } => {
                write!(f, "{path}: {message}")
            }
            Self::EntryMissing { entry, library } => write!(f, "'{entry}' is not in {library}"),
            Self::BaseNotOpen => f.write_str("the base backup is not open"),
            Self::BaseNotAFile => f.write_str("the base backup is not a file"),
            Self::LibraryClosed(name) => write!(f, "the library of '{name}' was closed"),
            Self::NothingChosen => f.write_str("no program chosen"),
            Self::TooManyPrograms { max } => write!(f, "at most {max} programs"),
            Self::SoundPathConflict { path } => {
                write!(f, "two libraries have different sounds at '{path}'")
            }
            Self::DestinationIsOpen(path) => {
                write!(
                    f,
                    "'{path}' is open as a source library; choose a different file"
                )
            }
        }
    }
}

impl std::error::Error for ManagerError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_name_what_failed() {
        let e = ManagerError::io(Path::new("a.ns4b"), "denied");
        assert_eq!(e.to_string(), "a.ns4b: denied");
        let e = ManagerError::format("x.ns4p", "bad header");
        assert_eq!(e.to_string(), "x.ns4p: bad header");
        let e = ManagerError::EntryMissing {
            entry: "p".into(),
            library: "lib".into(),
        };
        assert_eq!(e.to_string(), "'p' is not in lib");
        assert_eq!(
            ManagerError::TooManyPrograms { max: 512 }.to_string(),
            "at most 512 programs"
        );
        assert_eq!(ManagerError::NothingChosen.to_string(), "no program chosen");
    }
}
