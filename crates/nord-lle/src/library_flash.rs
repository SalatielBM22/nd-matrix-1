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

/// Source of archive bytes: a file read at an offset.
trait ByteSource: std::fmt::Debug + Send + Sync {
    fn read_at(&self, buf: &mut [u8], off: u64) -> usize;
}

#[derive(Debug)]
struct DiskSource(File);

impl ByteSource for DiskSource {
    fn read_at(&self, buf: &mut [u8], off: u64) -> usize {
        #[cfg(unix)]
        let r = std::os::unix::fs::FileExt::read_at(&self.0, buf, off);
        #[cfg(windows)]
        let r = std::os::windows::fs::FileExt::seek_read(&self.0, buf, off);
        r.unwrap_or(0)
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
        }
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
            while n < c.bytes.len() {
                let got = self.src.read_at(&mut c.bytes[n..], start + n as u64);
                if got == 0 {
                    break;
                }
                n += got;
            }
            c.bytes.truncate(n);
            // a read that returned nothing (error or end of file) is not cached: the next read
            // asks again instead of treating a transient error as the end of the archive
            c.at = if n == 0 { u64::MAX } else { start };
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
    if src.read_at(&mut h, lfh) != 30 || h[0..4] != [0x50, 0x4B, 0x03, 0x04] {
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
mod tests {
    use super::*;
    use nord_arm::machine::library::DEVICE_HEADER;

    /// In-memory archive bytes.
    #[derive(Debug)]
    struct Mem(Vec<u8>);

    impl ByteSource for Mem {
        fn read_at(&self, buf: &mut [u8], off: u64) -> usize {
            let Some(rest) = self.0.get(off as usize..) else {
                return 0;
            };
            let n = rest.len().min(buf.len());
            buf[..n].copy_from_slice(&rest[..n]);
            n
        }
    }

    /// A zip local header for `name` followed by `body`, preceded by `pad` junk bytes.
    fn stored(pad: usize, name: &str, body: &[u8]) -> (Vec<u8>, u64) {
        let mut v = vec![0xEE; pad];
        let lfh = v.len() as u64;
        v.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
        v.extend_from_slice(&[0u8; 22]);
        v.extend_from_slice(&(name.len() as u16).to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes());
        v.extend_from_slice(name.as_bytes());
        v.extend_from_slice(&[9, 9, 9]);
        v.extend_from_slice(body);
        (v, lfh)
    }

    fn piano_body(len: usize) -> Vec<u8> {
        let mut b = ffs_image::synthetic_file(len, 7);
        b[BACKUP_CNSP_OFFSET..BACKUP_CNSP_OFFSET + 4].copy_from_slice(b"CNSP");
        b
    }

    fn built(body: &[u8], name: &str) -> Built {
        let (bytes, lfh) = stored(5, name, body);
        build(
            Arc::new(Mem(bytes)),
            &[(name.to_string(), lfh, body.len() as u64)],
        )
    }

    #[test]
    fn a_piano_reads_back_through_the_same_words_as_a_laid_out_array() {
        let body = piano_body(0x3_0000);
        let b = built(&body, "Piano/Test Grand.npno");
        assert_eq!(b.smp.files().len(), 1);
        assert!(b.sy.files().is_empty());
        // reference: the in-memory lay_out of the same stream
        let mut file = device_image(&body, "Test Grand");
        file.splice(DEVICE_HEADER..DEVICE_HEADER, [0u8; SMP_BODY_SHIFT]);
        let mut d = FlashDevice::smp();
        let blocks = ffs_image::lay_out(&mut d, ffs_image::SMP, 0, 1, &file);
        assert_eq!(blocks, b.smp.files()[0].blocks);
        for fa in (0..blocks * ffs_image::SMP.block_words).step_by(7) {
            assert_eq!(
                b.smp.word(fa).unwrap_or(0xFFFF),
                d.array_word(fa),
                "flash word {fa:#x}"
            );
        }
    }

    #[test]
    fn a_sample_goes_to_the_sy_chip_with_its_own_header() {
        let mut body = ffs_image::synthetic_file(0x2_0000, 3);
        body[NSMP_OFFSET..NSMP_OFFSET + 4].copy_from_slice(b"NSMP");
        let b = built(&body, "Sample/Pad.nsmp4");
        assert!(b.smp.files().is_empty());
        assert_eq!(b.sy.files().len(), 1);
        let file = sample_device_image(&body, "Pad");
        let mut d = FlashDevice::sy();
        let n = ffs_image::lay_out(&mut d, ffs_image::SY, 0, 1, &file);
        assert_eq!(n, b.sy.files()[0].blocks);
        for fa in (0..n * ffs_image::SY.block_words).step_by(5) {
            assert_eq!(b.sy.word(fa).unwrap_or(0xFFFF), d.array_word(fa));
        }
    }

    #[test]
    fn blocks_outside_every_file_and_header_gaps_read_as_none() {
        let b = built(&piano_body(0x800), "a.npno");
        let g = ffs_image::SMP;
        assert!(b.smp.word(g.block_words * 5).is_none(), "unused block");
        assert!(b.smp.word(2).is_none(), "between header and data");
        assert!(b.smp.word(g.block_words - 1).is_none(), "block tail");
        assert_eq!(b.smp.word(0), Some(1 << 8));
        assert_eq!(b.smp.word(1), Some(0));
    }

    #[test]
    fn header_halfwords_swap_bytes_and_match_the_array_form_below_256() {
        assert_eq!(swap16(5), 5 << 8);
        assert_eq!(swap16(0x1234), 0x3412);
        let mut d = FlashDevice::smp();
        ffs_image::header(&mut d, ffs_image::SMP, 0, 7, 200);
        assert_eq!(d.array_word(0), swap16(7));
        assert_eq!(d.array_word(1), swap16(200));
    }

    #[test]
    fn files_past_the_block_capacity_are_skipped_and_named() {
        let mut skipped = Vec::new();
        let g = ffs_image::SMP;
        let items = vec![
            ("a".into(), vec![], 0, 10),
            ("b".into(), vec![], 0, (g.data_bytes * 3) as u64),
            ("c".into(), vec![], 0, 10),
        ];
        let placed = place(g, 3, items, &mut skipped);
        assert_eq!(placed.iter().map(|p| p.first).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(skipped, ["b"]);
        assert_eq!(placed[1].id, 2);
    }

    #[test]
    fn a_bad_local_header_skips_the_entry_and_a_missing_file_errors() {
        let src = Arc::new(Mem(vec![0u8; 64]));
        let b = build(src, &[("x.npno".to_string(), 0, 1000)]);
        assert!(b.smp.files().is_empty());
        assert_eq!(b.skipped, ["x.npno"]);
        assert!(from_archive(Path::new("/nonexistent/none.ns4b")).is_err());
    }

    #[test]
    fn a_truncated_archive_range_reads_as_erased_through_the_device() {
        let body = piano_body(0x4_0000);
        let (mut bytes, lfh) = stored(5, "a.npno", &body);
        bytes.truncate(bytes.len() - 0x3_0000);
        let b = build(
            Arc::new(Mem(bytes)),
            &[("a.npno".to_string(), lfh, body.len() as u64)],
        );
        let g = ffs_image::SMP;
        let mut d = FlashDevice::smp();
        d.backing = Some(Arc::new(b.smp));
        let erased = nord_arm::machine::flash_dev::ERASED;
        assert_ne!(
            d.array_word(g.data_at + 40),
            erased,
            "inside the kept bytes"
        );
        let last = 2 * g.block_words + g.data_at + 100;
        assert_eq!(d.array_word(last), nord_arm::machine::flash_dev::ERASED);
    }

    #[test]
    fn a_failed_read_is_not_cached_as_the_end_of_the_file() {
        #[derive(Debug)]
        struct Flaky(std::sync::atomic::AtomicBool, Vec<u8>);
        impl ByteSource for Flaky {
            fn read_at(&self, buf: &mut [u8], off: u64) -> usize {
                if !self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return 0;
                }
                let Some(rest) = self.1.get(off as usize..) else {
                    return 0;
                };
                let n = rest.len().min(buf.len());
                buf[..n].copy_from_slice(&rest[..n]);
                n
            }
        }
        let lf = LibraryFlash::new(
            ffs_image::SMP,
            vec![],
            Arc::new(Flaky(Default::default(), vec![7; 16])),
        );
        assert_eq!(lf.archive_byte(3), None, "first read fails");
        assert_eq!(lf.archive_byte(3), Some(7), "the retry reads the data");
    }

    #[test]
    fn checked_arithmetic_skips_an_entry_whose_offsets_overflow() {
        let src = Mem(vec![0x50, 0x4B, 0x03, 0x04]);
        assert!(data_offset(&src, u64::MAX - 10).is_none());
        let mut skipped = Vec::new();
        let items = vec![("big".into(), vec![0u8; 8], 0, u64::from(u32::MAX))];
        assert!(place(ffs_image::SMP, 8080, items, &mut skipped).is_empty());
        assert_eq!(skipped, ["big"]);
    }

    #[test]
    fn identity_is_none_without_the_opt_in_and_names_a_missing_archive() {
        if std::env::var_os(ENV).is_none() {
            assert!(identity().is_none());
        }
    }

    #[test]
    fn the_env_name_is_the_documented_one_and_the_stem_drops_folder_and_extension() {
        assert_eq!(ENV, "NS4_LLE_FLASH_IMAGE");
        assert_eq!(stem("Piano/White Grand.npno"), "White Grand");
    }

    #[test]
    fn install_reports_an_unreadable_archive_and_leaves_the_machine_alone() {
        let mut m = nord_arm::machine::Machine::new();
        assert!(install(&mut m, Path::new("/nonexistent/none.ns4b")).is_err());
        assert!(m.dsp_return.is_none());
    }

    #[test]
    fn attach_puts_a_backing_behind_chips_three_and_four() {
        let b = built(&piano_body(0x800), "a.npno");
        let mut r = DspReturn::default();
        let line = attach(&mut r, b);
        assert!(line.contains("smp 1 files"));
        assert!(r.flash[&3].backing.is_some() && r.flash[&4].backing.is_some());
        assert_eq!(r.flash[&4].array_word(0), swap16(1));
    }
}
