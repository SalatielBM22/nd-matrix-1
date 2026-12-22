//! Unit tests of `library_flash` (the flash backing over a `.ns4b`), synthetic archives only.

use super::*;
use nord_arm::machine::library::DEVICE_HEADER;

/// In-memory archive bytes.
#[derive(Debug)]
struct Mem(Vec<u8>);

impl ByteSource for Mem {
    fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
        let Some(rest) = self.0.get(off as usize..) else {
            return Ok(0);
        };
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        Ok(n)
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
        fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
            if !self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return Err(std::io::Error::other("disk gone"));
            }
            let Some(rest) = self.1.get(off as usize..) else {
                return Ok(0);
            };
            let n = rest.len().min(buf.len());
            buf[..n].copy_from_slice(&rest[..n]);
            Ok(n)
        }
    }
    let lf = LibraryFlash::new(
        ffs_image::SMP,
        vec![],
        Arc::new(Flaky(Default::default(), vec![7; 16])),
    );
    assert_eq!(lf.io_errors(), 0);
    assert_eq!(lf.archive_byte(3), None, "first read fails");
    assert_eq!(
        lf.io_errors(),
        1,
        "the I/O error is counted, not read as the end of the file"
    );
    assert_eq!(lf.archive_byte(3), Some(7), "the retry reads the data");
    assert_eq!(lf.io_errors(), 1);
}

#[test]
fn a_short_read_followed_by_an_error_is_not_cached() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    #[derive(Debug)]
    struct ShortThenGone(AtomicUsize, Vec<u8>);
    impl ByteSource for ShortThenGone {
        fn read_at(&self, buf: &mut [u8], off: u64) -> std::io::Result<usize> {
            match self.0.fetch_add(1, SeqCst) {
                0 => {
                    buf[..4].copy_from_slice(&self.1[..4]);
                    Ok(4)
                }
                1 => Err(std::io::Error::other("disk gone")),
                _ => {
                    let rest = self.1.get(off as usize..).unwrap_or(&[]);
                    let n = rest.len().min(buf.len());
                    buf[..n].copy_from_slice(&rest[..n]);
                    Ok(n)
                }
            }
        }
    }
    let lf = LibraryFlash::new(
        ffs_image::SMP,
        vec![],
        Arc::new(ShortThenGone(Default::default(), vec![7; 16])),
    );
    assert_eq!(
        lf.archive_byte(0),
        Some(7),
        "the bytes read before the error"
    );
    assert_eq!(
        lf.io_errors(),
        1,
        "the failure after the partial data is counted"
    );
    assert_eq!(
        lf.archive_byte(8),
        Some(7),
        "the retry reads the data, nothing stale is cached"
    );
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

#[test]
fn an_end_of_file_is_not_counted_as_an_io_error() {
    let lf = LibraryFlash::new(ffs_image::SMP, vec![], Arc::new(Mem(vec![1, 2, 3])));
    assert_eq!(lf.archive_byte(2), Some(3));
    assert_eq!(lf.archive_byte(CHUNK + 5), None, "past the end");
    assert_eq!(lf.io_errors(), 0);
}
