//! A read-only flash image of the user's `.ns4b` sound library, served lazily to the ARM's block
//! layer (`docs/research/lle-flash-reads.md`, opt-in `NS4_LLE_FLASH_IMAGE=<path to .ns4b>`).
//!
//! The `.ns4b` is a `ZIP_STORED` archive, so every library file is a byte range of the archive
//! file. [`LibraryFlash`] lays those ranges out as FFS blocks (the format of
//! [`crate::ffs_image`]) without copying them: a flash word read is answered from the archive with
//! a positional read behind a one chunk cache. Nothing from the archive is held beyond that chunk,
//! written to disk or committed (D20, D128). The device header in front of each file is the same
//! synthetic one [`nord_arm::machine::library::device_image`] and
//! [`crate::sample_bind::sample_device_image`] build.
//!
//! | Item | Value | Tag |
//! |---|---|---|
//! | `.npno` pianos go to the SMP chip (4), `.nsmp4` samples to the SY chip (3) | the chips' sound managers (`ffs-mount.md` s1) | VERIFIED (object dump, `ffs-mount.md`) |
//! | file id = 1 + index among the files of that chip, in archive order | placeholder: the real id allocation is not known | ASSUMED |
//! | block capacity SMP 8080, SY 8192 | block table objects after the boot (`golden-audio.md` s23) | VERIFIED (object dump) |
//! | header halfwords are the id / sequence with the two bytes swapped | `ffs_image` (`sy_flash_mount.rs`); the id `<< 8` form of `ffs_image::header` equals it below 256 | VERIFIED (ids below 256); above that ASSUMED |
//!
//! The chunk cache sits behind a `Mutex`. This is the ARM bus model, not a render path
//! (`process_block` / `render_frame` never reach it).

use crate::ffs_image::{self, Geometry, SMP_BODY_SHIFT, STREAM_HEAD};
use crate::sample_bind::{sample_device_image, NSMP_OFFSET};
use nord_arm::machine::dsp_return::DspReturn;
use nord_arm::machine::flash_backing::FlashBacking;
use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::library::{device_image, BACKUP_CNSP_OFFSET};
use nord_core::cbin::Ns4BackupArchive;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Environment variable naming the `.ns4b` whose library the flash serves (default: unset, the
/// flash reads as erased, digests unchanged).
pub const ENV: &str = "NS4_LLE_FLASH_IMAGE";
/// Block capacity of the SMP volume 0 table. VERIFIED: `golden-audio.md` s23 (object dump).
pub const SMP_BLOCKS: u32 = 8080;
/// Block capacity of the SY table. VERIFIED: `golden-audio.md` s23 (object dump).
pub const SY_BLOCKS: u32 = 8192;
/// Cache chunk of the archive reads. ASSUMED: any size works, this one keeps sector scans cheap.
const CHUNK: u64 = 64 * 1024;

/// Path from the environment, if the opt-in is set and non-empty.
pub fn path_from_env() -> Option<std::path::PathBuf> {
    std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .map(Into::into)
}

/// Identity of the served archive for run fingerprints: path, size and modification time
/// (seconds). `None` when the opt-in is off; a stat failure is part of the identity, so a
/// vanished archive cannot share a fingerprint with a present one.
pub fn identity() -> Option<String> {
    let p = path_from_env()?;
    Some(match std::fs::metadata(&p) {
        Ok(m) => {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            format!("{}|{}|{}", p.display(), m.len(), t)
        }
        Err(e) => format!("{}|unreadable|{e}", p.display()),
    })
}

/// Swaps the two bytes of a 16 bit header halfword.
fn swap16(v: u32) -> u32 {
    ((v & 0xFF) << 8) | ((v >> 8) & 0xFF)
}

/// One library file laid out as blocks `first .. first + blocks` of a chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub name: String,
    pub id: u32,
    pub first: u32,
    pub blocks: u32,
    /// Stream bytes before the archive range: length word, two zero words, device header.
    head: Vec<u8>,
    /// Archive file offset of the first served byte and the byte count from there.
    range: (u64, u64),
}

/// Source of archive bytes: a file read at an offset. `Ok(0)` is the end of the archive; an `Err`
/// is an I/O error, which [`LibraryFlash`] counts and logs once instead of reading it as the end.
trait ByteSource: std::fmt::Debug + Send + Sync {
    fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<usize>;
}

#[derive(Debug)]
struct DiskSource(File);

impl ByteSource for DiskSource {
    fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
        #[cfg(unix)]
        let r = std::os::unix::fs::FileExt::read_at(&self.0, buf, off);
        #[cfg(windows)]
        let r = std::os::windows::fs::FileExt::seek_read(&self.0, buf, off);
        r
    }
}

#[derive(Debug)]
struct Chunk {
    at: u64,
    bytes: Vec<u8>,
}

/// Lazy flash backing of one chip.
#[derive(Debug)]
pub struct LibraryFlash {
    geometry: Geometry,
    files: Vec<Placed>,
    src: Arc<dyn ByteSource>,
    cache: Mutex<Chunk>,
    /// Reads of the archive that failed with an I/O error (not the end of the file).
    io_errors: AtomicU64,
}

impl LibraryFlash {
    fn new(geometry: Geometry, files: Vec<Placed>, src: Arc<dyn ByteSource>) -> Self {
        Self {
            geometry,
            files,
            src,
            cache: Mutex::new(Chunk {
                at: u64::MAX,
                bytes: Vec::new(),
            }),
            io_errors: AtomicU64::new(0),
        }
    }

    /// Archive reads that failed with an I/O error so far. The word that needed the bytes reads
    /// as erased and the failed read is not cached, so a later read asks again.
    pub fn io_errors(&self) -> u64 {
        self.io_errors.load(Ordering::Relaxed)
    }

    pub fn files(&self) -> &[Placed] {
        &self.files
    }

    /// Blocks used.
    pub fn blocks_used(&self) -> u32 {
        self.files.last().map_or(0, |f| f.first + f.blocks)
    }

    fn file_of_block(&self, b: u32) -> Option<&Placed> {
        let i = self.files.partition_point(|f| f.first <= b);
        let f = self.files.get(i.checked_sub(1)?)?;
        (b < f.first + f.blocks).then_some(f)
    }

    /// Byte at archive offset `off` through the chunk cache (`None` past the file end).
    fn archive_byte(&self, off: u64) -> Option<u8> {
        let mut c = self.cache.lock().ok()?;
        let start = off - off % CHUNK;
        if c.at != start {
            c.bytes.resize(CHUNK as usize, 0);
            let mut n = 0;
            let mut failed = false;
            while n < c.bytes.len() {
                match self.src.read_at(&mut c.bytes[n..], start + n as u64) {
                    Ok(0) => break,
                    Ok(got) => n += got,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        // the first failure is logged, the rest only counted (a dying disk would
                        // otherwise print once per word)
                        if self.io_errors.fetch_add(1, Ordering::Relaxed) == 0 {
                            eprintln!(
                                "library_flash: archive read failed at offset {}: {e} \
                                 (served as erased, not cached)",
                                start + n as u64
                            );
                        }
                        failed = true;
                        break;
                    }
                }
            }
            c.bytes.truncate(n);
            // an error, or a read that returned nothing, is not cached: the next read asks again
            // instead of treating a transient error as the end of the archive (the bytes read
            // before an error are still served this once)
            c.at = if failed || n == 0 { u64::MAX } else { start };
        }
        c.bytes.get((off - start) as usize).copied()
    }

    /// Byte `pos` of the stream of `f` (`None` past its end: the rest of the last block stays erased).
    fn stream_byte(&self, f: &Placed, pos: u64) -> Option<u8> {
        if let Some(b) = f.head.get(pos as usize) {
            return Some(*b);
        }
        let k = pos - f.head.len() as u64;
        if k < f.range.1 {
            return self.archive_byte(f.range.0 + k);
        }
        None
    }
}

impl FlashBacking for LibraryFlash {
    fn word(&self, fa: u32) -> Option<u32> {
        let g = self.geometry;
        let (block, off) = (fa / g.block_words, fa % g.block_words);
        let f = self.file_of_block(block)?;
        let seq = block - f.first;
        match off {
            0 => Some(swap16(f.id)),
            1 => Some(swap16(seq)),
            o if (g.data_at..g.data_at + g.data_bytes as u32 / 2).contains(&o) => {
                let pos = u64::from(seq) * g.data_bytes as u64 + u64::from(o - g.data_at) * 2;
                let hi = self.stream_byte(f, pos)?;
                let lo = self.stream_byte(f, pos + 1).unwrap_or(0);
                Some((u32::from(hi) << 8) | u32::from(lo))
            }
            _ => None,
        }
    }
}

/// What [`from_archive`] built.
#[derive(Debug)]
pub struct Built {
    /// Pianos on the SMP chip (comm index 4).
    pub smp: LibraryFlash,
    /// Samples on the SY chip (comm index 3).
    pub sy: LibraryFlash,
    /// Files that did not fit their chip's block table.
    pub skipped: Vec<String>,
}

/// Offset of the first data byte of a stored zip entry whose local header is at `lfh`.
fn data_offset(src: &dyn ByteSource, lfh: u64) -> Option<u64> {
    let mut h = [0u8; 30];
    if !matches!(src.read_at(&mut h, lfh), Ok(30)) || h[0..4] != [0x50, 0x4B, 0x03, 0x04] {
        return None;
    }
    let n = u64::from(u16::from_le_bytes([h[26], h[27]]));
    let x = u64::from(u16::from_le_bytes([h[28], h[29]]));
    lfh.checked_add(30)?.checked_add(n)?.checked_add(x)
}

fn stem(name: &str) -> &str {
    let base = name.rsplit('/').next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(s, _)| s)
}

/// One file to place: name, device header bytes, archive offset and length of the body.
type Item = (String, Vec<u8>, u64, u64);

/// Lays `items` out on `g`, at most `cap` blocks, ids from 1.
fn place(g: Geometry, cap: u32, items: Vec<Item>, skipped: &mut Vec<String>) -> Vec<Placed> {
    let (mut next, mut out) = (0u32, Vec::new());
    for (name, hdr, off, len) in items {
        let total = usize::try_from(len)
            .ok()
            .and_then(|l| l.checked_add(hdr.len()))
            .filter(|t| u32::try_from(*t).is_ok());
        let Some(total) = total else {
            skipped.push(name);
            continue;
        };
        let mut head = Vec::with_capacity(STREAM_HEAD + hdr.len());
        head.extend_from_slice(&(total as u32).to_le_bytes());
        head.extend_from_slice(&[0u8; 8]);
        head.extend_from_slice(&hdr);
        let blocks = ffs_image::blocks_for(g, total);
        if next + blocks > cap {
            skipped.push(name);
            continue;
        }
        out.push(Placed {
            name,
            id: out.len() as u32 + 1,
            first: next,
            blocks,
            head,
            range: (off, len),
        });
        next += blocks;
    }
    out
}

fn build(src: Arc<dyn ByteSource>, entries: &[(String, u64, u64)]) -> Built {
    let mut skipped = Vec::new();
    let (mut pianos, mut samples) = (Vec::new(), Vec::new());
    for (name, lfh, size) in entries {
        let lower = name.to_ascii_lowercase();
        let (is_p, is_s) = (lower.ends_with(".npno"), lower.ends_with(".nsmp4"));
        if !(is_p || is_s) {
            continue;
        }
        let Some(data) = data_offset(&*src, *lfh) else {
            skipped.push(name.clone());
            continue;
        };
        let skip = if is_p {
            BACKUP_CNSP_OFFSET
        } else {
            NSMP_OFFSET
        } as u64;
        let Some(len) = size.checked_sub(skip) else {
            skipped.push(name.clone());
            continue;
        };
        let Some(off) = data.checked_add(skip) else {
            skipped.push(name.clone());
            continue;
        };
        if is_p {
            let mut hdr = device_image(&[], stem(name));
            hdr.extend_from_slice(&[0u8; SMP_BODY_SHIFT]);
            pianos.push((name.clone(), hdr, off, len));
        } else {
            let hdr = sample_device_image(&[], stem(name));
            samples.push((name.clone(), hdr, off, len));
        }
    }
    let smp = place(ffs_image::SMP, SMP_BLOCKS, pianos, &mut skipped);
    let sy = place(ffs_image::SY, SY_BLOCKS, samples, &mut skipped);
    Built {
        smp: LibraryFlash::new(ffs_image::SMP, smp, src.clone()),
        sy: LibraryFlash::new(ffs_image::SY, sy, src),
        skipped,
    }
}

/// Opens `path` (a `ZIP_STORED` `.ns4b`) and lays its pianos and samples out. Read only.
pub fn from_archive(path: &Path) -> Result<Built, String> {
    let archive = Ns4BackupArchive::open(path).map_err(|e| format!("{}: {e:?}", path.display()))?;
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries: Vec<(String, u64, u64)> = archive
        .entries()
        .iter()
        .filter(|e| e.compression_method == 0)
        .map(|e| (e.name.clone(), e.local_header_offset, e.uncompressed_size))
        .collect();
    Ok(build(Arc::new(DiskSource(file)), &entries))
}

/// Puts the library behind chips 3 (SY) and 4 (SMP) of `r`. Returns a one line report.
pub fn attach(r: &mut DspReturn, b: Built) -> String {
    let line = format!(
        "flash image: smp {} files {} blocks, sy {} files {} blocks, skipped {}",
        b.smp.files().len(),
        b.smp.blocks_used(),
        b.sy.files().len(),
        b.sy.blocks_used(),
        b.skipped.len()
    );
    let mut sy = FlashDevice::sy();
    sy.backing = Some(Arc::new(b.sy));
    let mut smp = FlashDevice::smp();
    smp.backing = Some(Arc::new(b.smp));
    r.attach_flash(3, sy);
    r.attach_flash(4, smp);
    line
}

/// Opt-in set-up for [`crate::arm::Arm0::boot_with`]: when `NS4_LLE_FLASH_IMAGE` names a `.ns4b`,
/// installs the DSP return with the library behind chips 3 and 4. Returns the report line, `None`
/// when the opt-in is off.
pub fn install(m: &mut nord_arm::machine::Machine, path: &Path) -> Result<String, String> {
    let built = from_archive(path)?;
    m.install_dsp_return();
    let r = m.dsp_return.as_mut().ok_or("no DSP return")?;
    Ok(attach(r, built))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn the_env_name_is_the_documented_one_and_the_stem_drops_folder_and_extension() {
        assert_eq!(ENV, "NS4_LLE_FLASH_IMAGE");
        assert_eq!(stem("Piano/White Grand.npno"), "White Grand");
    }
}
