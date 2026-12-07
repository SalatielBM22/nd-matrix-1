//! One open library: a `.ns4b` backup or a `.ns4pbundle` (any `ZIP_STORED` Nord archive).
//!
//! Lists its programs with their header location and the piano / sample entries each one uses,
//! resolved the way the instrument does: by the name hash stored in the program
//! (`Ns4BackupArchive::resolve_program_sounds`, `docs/specs/cbin-and-presets.md` section 4.1).

use crate::error::ManagerError;
use nord_core::cbin::{CbinFile, Ns4BackupArchive, ProgramDecoded};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};

/// A program entry of a library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramEntry {
    /// Archive path, e.g. `Program/Bank A/Grand Lady.ns4p`.
    pub entry: String,
    /// Program name: the file stem (the name is not stored inside the `.ns4p`).
    pub name: String,
    /// Header bank (`0` = A) and location (`0..63`).
    pub bank: u16,
    pub loc: u16,
    /// `.npno` / `.nsmp4` entries of this library the program uses, without repeats.
    pub sounds: Vec<String>,
    /// Pianos and samples the program names but this library does not hold.
    pub missing_sounds: usize,
}

/// Name hashes of the pianos (`.npno`) and samples (`.nsmp4`) a program uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundHashes {
    pub pianos: Vec<u32>,
    pub samples: Vec<u32>,
}

impl SoundHashes {
    /// Piano layers A/B with a model hash, Synth layers A/B/C in Sample mode.
    pub fn of(prog: &ProgramDecoded) -> Self {
        let mut pianos: Vec<u32> = [prog.piano.layer_a.name_hash, prog.piano.layer_b.name_hash]
            .into_iter()
            .filter(|&h| h != 0)
            .collect();
        pianos.dedup();
        let mut samples = Vec::new();
        for l in [
            &prog.synth.layer_a,
            &prog.synth.layer_b,
            &prog.synth.layer_c,
        ] {
            if l.osc_mode == nord_core::synth::SynthOscMode::Sample
                && l.sample_id != 0
                && !samples.contains(&l.sample_id)
            {
                samples.push(l.sample_id);
            }
        }
        Self { pianos, samples }
    }

    /// Hashes of a raw `.ns4p` (empty when it does not decode).
    pub fn of_bytes(bytes: &[u8]) -> Self {
        CbinFile::parse(bytes)
            .and_then(|f| ProgramDecoded::from_cbin_file(&f))
            .map(|p| Self::of(&p))
            .unwrap_or_default()
    }
}

/// Where the archive bytes come from.
#[derive(Debug, Clone)]
enum Source {
    File(PathBuf),
    #[cfg(test)]
    Memory(std::sync::Arc<Vec<u8>>),
}

/// An open library.
#[derive(Debug, Clone)]
pub struct Library {
    /// Short name shown in the list (file name).
    pub label: String,
    pub archive: Ns4BackupArchive,
    /// Programs sorted by bank and location, then name.
    pub programs: Vec<ProgramEntry>,
    /// `.ns4p` entries that could not be read or parsed and are not listed.
    pub skipped_programs: usize,
    source: Source,
}

impl Library {
    /// Opens the archive at `path` and reads its program headers.
    pub fn open(path: &Path) -> Result<Self, ManagerError> {
        let archive = Ns4BackupArchive::open(path)
            .map_err(|e| ManagerError::format(path.display().to_string(), e))?;
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("library")
            .to_string();
        let mut lib = Self {
            label,
            archive,
            programs: Vec::new(),
            skipped_programs: 0,
            source: Source::File(path.to_path_buf()),
        };
        lib.load_programs()?;
        Ok(lib)
    }

    /// A library held in memory (tests).
    #[cfg(test)]
    pub fn from_bytes(label: &str, bytes: Vec<u8>) -> Result<Self, ManagerError> {
        let archive =
            Ns4BackupArchive::from_bytes(&bytes).map_err(|e| ManagerError::format(label, e))?;
        let mut lib = Self {
            label: label.to_string(),
            archive,
            programs: Vec::new(),
            skipped_programs: 0,
            source: Source::Memory(std::sync::Arc::new(bytes)),
        };
        lib.load_programs()?;
        Ok(lib)
    }

    /// Path on disk (`None` for an in-memory test library).
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            Source::File(p) => Some(p),
            #[cfg(test)]
            Source::Memory(_) => None,
        }
    }

    fn with_reader<T>(
        &self,
        f: impl FnOnce(&mut dyn ReadSeek) -> Result<T, ManagerError>,
    ) -> Result<T, ManagerError> {
        match &self.source {
            Source::File(p) => {
                let file = File::open(p).map_err(|e| ManagerError::io(p, e))?;
                f(&mut BufReader::new(file))
            }
            #[cfg(test)]
            Source::Memory(b) => f(&mut std::io::Cursor::new(b.as_slice())),
        }
    }

    /// Bytes of the entry called `name`.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, ManagerError> {
        let idx = self
            .archive
            .entries()
            .iter()
            .position(|e| e.name == name)
            .ok_or_else(|| ManagerError::EntryMissing {
                entry: name.to_string(),
                library: self.label.clone(),
            })?;
        self.with_reader(|r| {
            self.archive
                .read_entry_by_index(&mut ReadSeekRef(r), idx)
                .map_err(|e| ManagerError::format(name, e))
        })
    }

    /// Entry of the piano with name hash `h`.
    pub fn piano_entry(&self, h: u32) -> Option<&str> {
        self.archive.find_piano_by_hash(h).map(|e| e.name.as_str())
    }

    /// Entry of the sample with id `h`.
    pub fn sample_entry(&self, h: u32) -> Option<&str> {
        self.archive.find_sample_by_id(h).map(|e| e.name.as_str())
    }

    /// Size in bytes of the entry `name` (0 when absent).
    pub fn entry_size(&self, name: &str) -> u64 {
        self.archive
            .entries()
            .iter()
            .find(|e| e.name == name)
            .map_or(0, |e| e.uncompressed_size)
    }

    /// Program entry called `entry`.
    pub fn program(&self, entry: &str) -> Option<&ProgramEntry> {
        self.programs.iter().find(|p| p.entry == entry)
    }

    /// Resolves the sounds of a program's hashes in this library: `(found entries, missing)`.
    pub fn resolve(&self, h: &SoundHashes) -> (Vec<String>, usize) {
        let mut found = Vec::new();
        let mut missing = 0;
        let pianos = h.pianos.iter().map(|&x| self.piano_entry(x));
        let samples = h.samples.iter().map(|&x| self.sample_entry(x));
        for hit in pianos.chain(samples) {
            match hit {
                Some(e) if !found.iter().any(|f: &String| f == e) => found.push(e.to_string()),
                Some(_) => {}
                None => missing += 1,
            }
        }
        (found, missing)
    }

    /// Fills `programs` and `skipped_programs` from the archive's `.ns4p` entries.
    fn load_programs(&mut self) -> Result<(), ManagerError> {
        let entries: Vec<(usize, String)> = self
            .archive
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| e.name.to_ascii_lowercase().ends_with(".ns4p"))
            .map(|(i, e)| (i, e.name.clone()))
            .collect();
        let mut out = Vec::with_capacity(entries.len());
        let mut skipped = 0;
        self.with_reader(|r| {
            let mut r = ReadSeekRef(r);
            for (i, name) in entries {
                let Ok(bytes) = self.archive.read_entry_by_index(&mut r, i) else {
                    skipped += 1;
                    continue;
                };
                let Ok(file) = CbinFile::parse(&bytes) else {
                    skipped += 1;
                    continue;
                };
                let (sounds, missing_sounds) = self.resolve(&SoundHashes::of_bytes(&bytes));
                out.push(ProgramEntry {
                    name: stem(&name),
                    entry: name,
                    bank: file.header.bank_index,
                    loc: file.header.location_index,
                    sounds,
                    missing_sounds,
                });
            }
            Ok(())
        })?;
        out.sort_by(|a, b| (a.bank, a.loc, &a.name).cmp(&(b.bank, b.loc, &b.name)));
        self.programs = out;
        self.skipped_programs = skipped;
        Ok(())
    }
}

/// File stem of an archive path (`Program/Bank A/Grand.ns4p` -> `Grand`).
pub fn stem(entry: &str) -> String {
    Path::new(entry)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(entry)
        .to_string()
}

/// `Read + Seek` as one object-safe trait.
pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// Sized wrapper so a `&mut dyn ReadSeek` can be passed to generic `R: Read + Seek` APIs.
struct ReadSeekRef<'a>(&'a mut dyn ReadSeek);

impl Read for ReadSeekRef<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for ReadSeekRef<'_> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! Small in-memory libraries shared by the tests of every module.
    use super::*;
    use nord_core::cbin::{nord_name_hash, stored_archive};
    use nord_core::synth::SynthOscMode;

    /// A program at `(bank, loc)` using piano `piano` on layer A and sample `sample` on synth A.
    pub fn program(bank: u16, loc: u16, piano: Option<&str>, sample: Option<&str>) -> Vec<u8> {
        let mut p = ProgramDecoded::default();
        if let Some(stem) = piano {
            p.piano.layer_a.name_hash = nord_name_hash(stem);
        }
        if let Some(stem) = sample {
            p.synth.layer_a.osc_mode = SynthOscMode::Sample;
            p.synth.layer_a.sample_id = nord_name_hash(stem);
        }
        p.to_cbin_file(bank, loc).expect("program").to_bytes()
    }

    /// A stored archive of `(name, data)` entries.
    pub fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        stored_archive(entries).expect("archive")
    }

    /// Backup: `Warm` at A:11 using piano `Grand X`, `Bright` at A:12; holds `Grand X`.
    pub fn base() -> Library {
        let warm = program(0, 0, Some("Grand X"), None);
        let bright = program(0, 1, None, None);
        let bytes = archive(&[
            ("meta.xml", b"<backup product_id=\"46\"/>"),
            ("Program/Bank A/Warm.ns4p", &warm),
            ("Program/Bank A/Bright.ns4p", &bright),
            ("Piano/Grand/Grand X.npno", b"grand-x"),
        ]);
        Library::from_bytes("base.ns4b", bytes).expect("base")
    }

    /// Bundle: `Lo-Fi` (G:11) using piano `EP Y` and sample `Pad Z`, both inside the bundle.
    pub fn bundle() -> Library {
        let lofi = program(6, 0, Some("EP Y"), Some("Pad Z"));
        let bytes = archive(&[
            ("Program/Bank G/Lo-Fi.ns4p", &lofi),
            ("Piano/Electric/EP Y.npno", b"ep-y"),
            ("Samp Lib/Samp Lib/Pad Z.nsmp4", b"pad-z"),
            ("meta.xml", b"<bundle version=\"1\" product=\"46\"/>"),
        ]);
        Library::from_bytes("pack.ns4pbundle", bytes).expect("bundle")
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn programs_are_listed_by_header_slot_with_the_sounds_they_use() {
        let base = base();
        let names: Vec<_> = base
            .programs
            .iter()
            .map(|p| (p.name.as_str(), p.bank, p.loc))
            .collect();
        assert_eq!(names, vec![("Warm", 0, 0), ("Bright", 0, 1)]);
        assert_eq!(base.programs[0].sounds, vec!["Piano/Grand/Grand X.npno"]);
        assert_eq!(base.programs[0].missing_sounds, 0);
        assert!(base.programs[1].sounds.is_empty());

        let b = bundle();
        let lofi = b.program("Program/Bank G/Lo-Fi.ns4p").expect("lofi");
        assert_eq!((lofi.bank, lofi.loc), (6, 0));
        assert_eq!(
            lofi.sounds,
            vec![
                "Piano/Electric/EP Y.npno".to_string(),
                "Samp Lib/Samp Lib/Pad Z.nsmp4".to_string()
            ]
        );
    }

    #[test]
    fn sounds_missing_from_the_library_are_counted_not_invented() {
        let lofi = program(6, 0, Some("EP Y"), Some("Pad Z"));
        let lib = Library::from_bytes("x", archive(&[("Program/Bank G/Lo-Fi.ns4p", &lofi)]))
            .expect("lib");
        assert!(lib.programs[0].sounds.is_empty());
        assert_eq!(lib.programs[0].missing_sounds, 2);
    }

    #[test]
    fn entries_read_back_and_unknown_names_are_an_error() {
        let b = bundle();
        assert_eq!(b.read("Piano/Electric/EP Y.npno").unwrap(), b"ep-y");
        assert_eq!(b.entry_size("Samp Lib/Samp Lib/Pad Z.nsmp4"), 5);
        assert!(b.read("nope").is_err());
        assert_eq!(stem("Program/Bank A/Grand Lady.ns4p"), "Grand Lady");
    }

    #[test]
    fn a_library_opens_from_disk() {
        let path = std::env::temp_dir().join(format!("ndm-lib-{}.ns4pbundle", std::process::id()));
        let lofi = program(6, 0, None, None);
        std::fs::write(&path, archive(&[("Program/Bank G/Lo-Fi.ns4p", &lofi)])).unwrap();
        let lib = Library::open(&path).expect("open");
        assert_eq!(lib.programs.len(), 1);
        assert_eq!(lib.path(), Some(path.as_path()));
        assert_eq!(lib.read("Program/Bank G/Lo-Fi.ns4p").unwrap(), lofi);
        std::fs::remove_file(&path).ok();
        assert!(Library::open(&path).is_err());
    }
}
