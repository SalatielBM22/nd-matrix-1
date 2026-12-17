//! DM image text of a firmware DSP machine, built from the user's OS update file (D128).
//!
//! The text is the format of `Machine::load_image` (`R,name,hex` start register lines and
//! `M,addr,hex hex ...` runs of non zero words). It is made of three parts:
//!
//! | Part | Source |
//! |---|---|
//! | DM words of the kept ranges | the core SRAM image of the loader stream ([`super::ldr`]) |
//! | install words, start registers | the delta text of the caller (our own capture of the ARM install) |
//! | words the ARM sends from its constants | the delta `A` lines: `bank0_CODE` at a byte offset |
//!
//! Delta lines (`#` and blank lines are ignored):
//!
//! * `R,name,hex`: a start register, copied to the text;
//! * `M,addr,hex hex ...`: inline words from `addr` (a `0` clears a loader word);
//! * `A,addr,count,offset`: `count` words from `addr`, read from `bank0_CODE` at byte `offset`
//!   (all hex). The line names where the user's own file holds the words; it carries none.

use super::ldr;
use std::collections::BTreeMap;

/// Polynomial rolling hash base (FNV-1a 64 prime).
const ROLL_BASE: u64 = 0x0000_0100_0000_01B3;

/// 64-bit polynomial rolling hash over `bytes`: `sum_{j} bytes[j] * ROLL_BASE^(len - 1 - j)`.
pub fn rolling_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |h, &b| {
        h.wrapping_mul(ROLL_BASE).wrapping_add(u64::from(b))
    })
}

fn hex(s: &str, line: &str) -> Result<u32, String> {
    u32::from_str_radix(s.trim(), 16).map_err(|_| format!("bad delta {line:?}"))
}

fn hex64(s: &str, line: &str) -> Result<u64, String> {
    u64::from_str_radix(s.trim(), 16).map_err(|_| format!("bad delta {line:?}"))
}

/// `bank0_CODE` byte offsets `[from, to)` that an OS version holds `delta` bytes later than the
/// offsets of the delta `A` lines (written for v1.66).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    pub from: u32,
    pub to: u32,
    pub delta: i32,
}

/// Offset shifts of OS v1.68 against v1.66 for the rodata the `A` lines read: derived by finding
/// each of the 53 `A` ranges of the Bass delta byte for byte in the v1.68 image, unique in every
/// case (`docs/research/os-1-68-vs-1-66.md` s4). The constants themselves are unchanged, so the
/// image fingerprint of the Bass image is the same; that guard is what accepts this table.
///
/// VERIFIED: `+0x368` for `0x270000..0x2B6000` (51 ranges), `+0x3A0` from `0x2D8644` on (2 ranges:
/// `0x442E0C`, `0x444187`).
pub const OS_V168: &[Shift] = &[
    Shift {
        from: 0x27_0000,
        to: 0x2B_6000,
        delta: 0x368,
    },
    Shift {
        from: 0x2D_8644,
        to: 0x60_0000,
        delta: 0x3A0,
    },
];

/// Every offset table to try, in order: the offsets as written (v1.66), then each later version.
pub const KNOWN_SHIFTS: [&[Shift]; 2] = [&[], OS_V168];

fn shifted(off: u32, len: u32, shifts: &[Shift]) -> Result<u32, String> {
    if shifts.is_empty() {
        return Ok(off);
    }
    let s = shifts
        .iter()
        .find(|s| s.from <= off && off.saturating_add(len) <= s.to)
        .ok_or_else(|| format!("offset {off:#x} is outside the known layout of this OS version"))?;
    Ok((i64::from(off) + i64::from(s.delta)) as u32)
}

/// The first of `tables` (offsets as written first, then each later OS) whose `build` result
/// satisfies `accept`. When none is accepted the result of the first table that built is returned
/// (the caller's guard then reports it); when none built, the last error.
pub fn pick_shifts<T>(
    tables: &[&[Shift]],
    mut build: impl FnMut(&[Shift]) -> Result<T, String>,
    accept: impl Fn(&T) -> bool,
) -> Result<T, String> {
    let mut first = None;
    let mut last_err = String::from("no offset table to try");
    for shifts in tables {
        match build(shifts) {
            Ok(v) if accept(&v) => return Ok(v),
            Ok(v) => {
                first.get_or_insert(v);
            }
            Err(e) => last_err = e,
        }
    }
    first.ok_or(last_err)
}

/// DM image text of the `keep` ranges `(base, words)` of the flat core `sram` image, after the
/// install `delta` (words from `code`, the `bank0_CODE` bytes, for its `A` lines), and the number
/// of non zero words.
pub fn dm_image_text(
    sram: &[u8],
    code: &[u8],
    keep: &[(u32, u32)],
    delta: &str,
) -> Result<(String, usize), String> {
    dm_image_text_shifted(sram, code, keep, delta, &[])
}

/// Locate every `(len_bytes, target_hash)` in `code` at any byte alignment via rolling hash.
/// Returns the first matching byte offset for each entry in `targets`.
pub fn find_ranges_by_hash(code: &[u8], targets: &[(usize, u64)]) -> Result<Vec<usize>, String> {
    let mut out = vec![None; targets.len()];
    let mut by_len: BTreeMap<usize, Vec<(usize, u64)>> = BTreeMap::new();
    for (idx, &(len, hash)) in targets.iter().enumerate() {
        if len == 0 {
            out[idx] = Some(0);
        } else {
            by_len.entry(len).or_default().push((idx, hash));
        }
    }
    for (len, items) in by_len {
        if len > code.len() {
            return Err(format!(
                "delta A range ({len} bytes) is longer than bank0_CODE ({} bytes)",
                code.len()
            ));
        }
        let pow_hi = ROLL_BASE.wrapping_pow((len - 1) as u32);
        let mut h = rolling_hash(&code[..len]);
        let mut remaining = items.len();
        let check = |pos: usize, h: u64, out: &mut [Option<usize>], rem: &mut usize| {
            for &(idx, want) in &items {
                if out[idx].is_none() && h == want {
                    out[idx] = Some(pos);
                    *rem -= 1;
                }
            }
        };
        check(0, h, &mut out, &mut remaining);
        for pos in 0..code.len() - len {
            if remaining == 0 {
                break;
            }
            h = h
                .wrapping_sub(u64::from(code[pos]).wrapping_mul(pow_hi))
                .wrapping_mul(ROLL_BASE)
                .wrapping_add(u64::from(code[pos + len]));
            check(pos + 1, h, &mut out, &mut remaining);
        }
        if remaining > 0 {
            let (idx, want) = items
                .iter()
                .find(|&&(idx, _)| out[idx].is_none())
                .copied()
                .unwrap();
            return Err(format!(
                "delta A range #{idx} ({len} bytes, hash {want:016x}) not found in bank0_CODE"
            ));
        }
    }
    Ok(out.into_iter().map(|o| o.unwrap()).collect())
}

/// [`dm_image_text`] resolving 5-field `A,addr,count,offset,hash` lines by content hash across
/// every byte offset (OS-version agnostic, D318). 4-field `A` lines use `offset` as written.
pub fn dm_image_text_by_hash(
    sram: &[u8],
    code: &[u8],
    keep: &[(u32, u32)],
    delta: &str,
) -> Result<(String, usize), String> {
    let mut hashed_targets = Vec::new();
    for line in delta
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split(',').collect();
        if let ["A", _, count, _, hash] = f.as_slice() {
            let n = hex(count, line)? as usize;
            let h = hex64(hash, line)?;
            hashed_targets.push((4 * n, h));
        }
    }
    let resolved = find_ranges_by_hash(code, &hashed_targets)?;
    let mut resolved_iter = resolved.into_iter();
    dm_image_text_with(sram, code, keep, delta, |line, _n, offset| {
        if line.split(',').count() >= 5 {
            Ok(resolved_iter.next().unwrap())
        } else {
            Ok(hex(offset, line)? as usize)
        }
    })
}

/// [`dm_image_text`] with the byte offsets of the `A` lines moved by `shifts` (none: as written).
pub fn dm_image_text_shifted(
    sram: &[u8],
    code: &[u8],
    keep: &[(u32, u32)],
    delta: &str,
    shifts: &[Shift],
) -> Result<(String, usize), String> {
    dm_image_text_with(sram, code, keep, delta, |line, n, offset| {
        Ok(shifted(hex(offset, line)?, 4 * n as u32, shifts)? as usize)
    })
}

fn dm_image_text_with(
    sram: &[u8],
    code: &[u8],
    keep: &[(u32, u32)],
    delta: &str,
    mut resolve_a: impl FnMut(&str, usize, &str) -> Result<usize, String>,
) -> Result<(String, usize), String> {
    let mut words: BTreeMap<u32, u32> = BTreeMap::new();
    for &(base, n) in keep {
        for a in base..base + n {
            words.insert(a, ldr::dm_word(sram, a));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for line in delta
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split(',').collect();
        match f.as_slice() {
            ["R", ..] => lines.push(line.to_string()),
            ["M", addr, vals] => {
                let a = hex(addr, line)?;
                for (k, v) in vals.split(' ').enumerate() {
                    words.insert(a + k as u32, hex(v, line)?);
                }
            }
            ["A", addr, count, offset] | ["A", addr, count, offset, _] => {
                let n = hex(count, line)? as usize;
                let (a, off) = (hex(addr, line)?, resolve_a(line, n, offset)?);
                let bytes = code
                    .get(off..off + 4 * n)
                    .ok_or_else(|| format!("delta {line:?} reads outside bank0_CODE"))?;
                for (k, c) in bytes.as_chunks::<4>().0.iter().enumerate() {
                    words.insert(a + k as u32, u32::from_le_bytes(*c));
                }
            }
            _ => return Err(format!("bad delta line {line:?}")),
        }
    }
    let nonzero: Vec<(u32, u32)> = words.into_iter().filter(|&(_, v)| v != 0).collect();
    let count = nonzero.len();
    let mut run: Vec<u32> = Vec::new();
    let mut start = 0u32;
    for (a, v) in nonzero {
        if !run.is_empty() && a != start + run.len() as u32 {
            lines.push(run_line(start, &run));
            run.clear();
        }
        if run.is_empty() {
            start = a;
        }
        run.push(v);
    }
    if !run.is_empty() {
        lines.push(run_line(start, &run));
    }
    Ok((lines.join("\n") + "\n", count))
}

fn run_line(start: u32, run: &[u32]) -> String {
    let words: Vec<String> = run.iter().map(|w| format!("{w:x}")).collect();
    format!("M,{start:x},{}", words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat SRAM image with two DM words in the range `0xC27E0..` and `0x95FFC`.
    fn sram() -> Vec<u8> {
        let mut sram = vec![0u8; ldr::SRAM_BYTES];
        for (a, v) in [(0xC_27E0u32, 0x3F80_0000u32), (0x9_5FFC, 5)] {
            sram[4 * a as usize..4 * a as usize + 4].copy_from_slice(&v.to_le_bytes());
        }
        sram
    }

    const KEEP: [(u32, u32); 2] = [(0x9_5FFC, 2), (0xC_27E0, 4)];

    #[test]
    fn the_text_merges_runs_applies_the_delta_and_drops_zero_words() {
        let delta = "# c\nR,i0,c00ea\nM,c27e1,4 5\nM,9,0\n";
        // the zero word at 0x9 is outside the kept ranges but still a (zero) word: dropped
        let (text, words) = dm_image_text(&sram(), &[], &KEEP, delta).unwrap();
        assert_eq!(words, 4);
        assert_eq!(text, "R,i0,c00ea\nM,95ffc,5\nM,c27e0,3f800000 4 5\n");
    }

    #[test]
    fn a_delta_zero_clears_a_loader_word() {
        let (text, _) = dm_image_text(&sram(), &[], &KEEP, "M,c27e0,0\n").unwrap();
        assert_eq!(text, "M,95ffc,5\n");
    }

    #[test]
    fn an_a_line_copies_words_from_the_code_bytes() {
        let mut code = vec![0u8; 0x20];
        code[0x10..0x18].copy_from_slice(&[1, 0, 0, 0, 0xFF, 0, 0, 0]);
        let (text, words) = dm_image_text(&sram(), &code, &KEEP, "A,c27e0,2,10\n").unwrap();
        assert_eq!(words, 3);
        assert_eq!(text, "M,95ffc,5\nM,c27e0,1 ff\n");
    }

    #[test]
    fn a_malformed_delta_or_a_read_outside_the_code_is_an_error() {
        for bad in ["X,1,2\n", "M,zz,1\n", "M,10,gg\n", "A,1,2\n", "A,1,1,100\n"] {
            assert!(
                dm_image_text(&sram(), &[0; 8], &KEEP, bad).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn shifts_move_the_a_line_offsets_and_unknown_offsets_are_an_error() {
        let mut code = vec![0u8; 0x40];
        code[0x30..0x34].copy_from_slice(&[7, 0, 0, 0]);
        let sh = [Shift {
            from: 0x10,
            to: 0x20,
            delta: 0x20,
        }];
        let (text, _) = dm_image_text_shifted(
            &sram(),
            &code,
            &KEEP,
            "A,c27e0,1,10
",
            &sh,
        )
        .unwrap();
        assert!(
            text.contains(
                "M,c27e0,7
"
            ),
            "{text}"
        );
        let e = dm_image_text_shifted(
            &sram(),
            &code,
            &KEEP,
            "A,c27e0,1,28
",
            &sh,
        )
        .unwrap_err();
        assert!(e.contains("outside the known layout"), "{e}");
        assert_eq!(shifted(0x2A_7000, 4, &[]).unwrap(), 0x2A_7000);
    }

    #[test]
    fn the_v168_table_is_ordered_and_does_not_overlap() {
        for w in OS_V168.windows(2) {
            assert!(w[0].from < w[0].to && w[0].to <= w[1].from);
        }
        assert_eq!(shifted(0x2A_765C, 4, OS_V168).unwrap(), 0x2A_79C4);
        assert_eq!(shifted(0x44_4187, 4, OS_V168).unwrap(), 0x44_4527);
        assert_eq!(KNOWN_SHIFTS[0].len(), 0);
    }

    #[test]
    fn a_range_that_runs_past_its_shift_piece_is_unknown() {
        let sh = [Shift {
            from: 0x10,
            to: 0x20,
            delta: 0x20,
        }];
        assert_eq!(shifted(0x10, 0x10, &sh).unwrap(), 0x30);
        assert!(shifted(0x1C, 8, &sh).is_err());
    }

    #[test]
    fn pick_shifts_takes_the_first_accepted_table_else_the_first_built() {
        // asymmetric fixture: the result of slot i depends on the table, not on the call order
        // (slot 0: 1 piece -> 10, slot 1: 2 pieces -> 20, slot 2: no piece -> 0)
        let tables: [&[Shift]; 3] = [&OS_V168[..1], OS_V168, &[]];
        let build = |s: &[Shift]| -> Result<usize, String> { Ok(s.len() * 10) };
        // everything accepted: the first slot, not the last (reverse or last-wins would give 0)
        assert_eq!(pick_shifts(&tables, build, |_| true).unwrap(), 10);
        // slots 0 and 1 accepted: the first (reverse order would give 20)
        assert_eq!(pick_shifts(&tables, build, |n| *n >= 10).unwrap(), 10);
        // only slot 1 accepted
        assert_eq!(pick_shifts(&tables, build, |n| *n == 20).unwrap(), 20);
        // only the last slot accepted
        assert_eq!(pick_shifts(&tables, build, |n| *n == 0).unwrap(), 0);
        // none accepted: the first built result (10), not the last (0)
        assert_eq!(pick_shifts(&tables, build, |_| false).unwrap(), 10);
        // the first table fails to build: the second is accepted, or the second is the fallback
        let fail_first = |s: &[Shift]| -> Result<usize, String> {
            if s.len() == 1 {
                Err("no".into())
            } else {
                Ok(s.len() * 10)
            }
        };
        assert_eq!(pick_shifts(&tables, fail_first, |_| true).unwrap(), 20);
        assert_eq!(pick_shifts(&tables, fail_first, |_| false).unwrap(), 20);
        // nothing builds: the last error
        let e = pick_shifts(&tables, |_| Err::<usize, _>("bad".into()), |_| true).unwrap_err();
        assert_eq!(e, "bad");
        assert!(pick_shifts::<usize>(&[], build, |_| true).is_err());
    }

    #[test]
    fn rolling_hash_finds_unaligned_a_ranges_and_errors_when_missing() {
        let mut code = vec![0u8; 64];
        // place 8 bytes at an unaligned offset 19
        let payload = [0x11u8, 0x22, 0x33, 0x44, 0xAA, 0xBB, 0xCC, 0xDD];
        code[19..27].copy_from_slice(&payload);
        let h = rolling_hash(&payload);
        assert_eq!(find_ranges_by_hash(&code, &[(8, h)]).unwrap(), vec![19]);
        let delta = format!("A,c27e0,2,0,{h:016x}\n");
        let (text, words) = dm_image_text_by_hash(&sram(), &code, &KEEP, &delta).unwrap();
        assert_eq!(words, 3);
        assert!(text.contains("M,c27e0,44332211 ddccbbaa"), "{text}");

        let err = find_ranges_by_hash(&code, &[(8, h ^ 1)]).unwrap_err();
        assert!(err.contains("not found in bank0_CODE"), "{err}");
    }
}
