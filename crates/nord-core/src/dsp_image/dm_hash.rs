//! Finds `bank0_CODE` ranges by content hash, so that an `A` line of a delta text names the words
//! whatever the OS version did with their offset (D318).

use super::dm_text::{shifted, KNOWN_SHIFTS};
use std::collections::BTreeMap;

/// Polynomial rolling hash base (FNV-1a 64 prime).
const ROLL_BASE: u64 = 0x0000_0100_0000_01B3;

/// 64-bit polynomial rolling hash over `bytes`: `sum_{j} bytes[j] * ROLL_BASE^(len - 1 - j)`.
pub fn rolling_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |h, &b| {
        h.wrapping_mul(ROLL_BASE).wrapping_add(u64::from(b))
    })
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

/// Byte offsets of the `(written offset, len, hash)` ranges: the written offset or one of the
/// [`KNOWN_SHIFTS`] of it when the content there has the hash, else the first match anywhere.
/// The search costs a pass over `bank0_CODE` per distinct length (most of the 190 ms the Bass
/// image took), and a v1.66 or v1.68 file needs none. Any match holds the same words.
pub(crate) fn resolve_hashed(
    code: &[u8],
    ranges: &[(u32, usize, u64)],
) -> Result<Vec<usize>, String> {
    let matches = |at: usize, len: usize, hash: u64| {
        at.checked_add(len)
            .and_then(|end| code.get(at..end))
            .is_some_and(|b| rolling_hash(b) == hash)
    };
    let hinted: Vec<Option<usize>> = ranges
        .iter()
        .map(|&(off, len, hash)| {
            KNOWN_SHIFTS
                .iter()
                .filter_map(|shifts| shifted(off, len as u32, shifts).ok())
                .map(|at| at as usize)
                .find(|&at| matches(at, len, hash))
        })
        .collect();
    let missing: Vec<(usize, u64)> = ranges
        .iter()
        .zip(&hinted)
        .filter(|(_, at)| at.is_none())
        .map(|(&(_, len, hash), _)| (len, hash))
        .collect();
    let mut searched = find_ranges_by_hash(code, &missing)?.into_iter();
    Ok(hinted
        .into_iter()
        .filter_map(|at| at.or_else(|| searched.next()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYLOAD: [u8; 8] = [0x11, 0x22, 0x33, 0x44, 0xAA, 0xBB, 0xCC, 0xDD];

    fn code_with(at: &[usize], len: usize) -> Vec<u8> {
        let mut code = vec![0u8; len];
        for &a in at {
            code[a..a + PAYLOAD.len()].copy_from_slice(&PAYLOAD);
        }
        code
    }

    #[test]
    fn rolling_hash_finds_unaligned_ranges_and_errors_when_missing() {
        let code = code_with(&[19], 64);
        let h = rolling_hash(&PAYLOAD);
        assert_eq!(find_ranges_by_hash(&code, &[(8, h)]).unwrap(), vec![19]);
        let err = find_ranges_by_hash(&code, &[(8, h ^ 1)]).unwrap_err();
        assert!(err.contains("not found in bank0_CODE"), "{err}");
    }

    #[test]
    fn the_written_offset_wins_over_a_search_and_a_wrong_one_is_searched() {
        // two copies: the search would answer 3, the written offset 40 is taken without one
        let code = code_with(&[3, 40], 64);
        let h = rolling_hash(&PAYLOAD);
        assert_eq!(resolve_hashed(&code, &[(40, 8, h)]).unwrap(), vec![40]);
        assert_eq!(resolve_hashed(&code, &[(41, 8, h)]).unwrap(), vec![3]);
        // past the end of the code: searched, not a panic
        assert_eq!(resolve_hashed(&code, &[(1000, 8, h)]).unwrap(), vec![3]);
        // hinted and searched ranges keep their order
        assert_eq!(
            resolve_hashed(&code, &[(41, 8, h), (40, 8, h)]).unwrap(),
            vec![3, 40]
        );
        assert!(resolve_hashed(&code, &[(40, 8, h ^ 1)]).is_err());
    }

    #[test]
    fn a_range_moved_by_a_known_shift_is_read_there() {
        // v1.68 holds 0x270000.. at +0x368
        let at = 0x27_0000 + 0x368;
        let code = code_with(&[at], at + 16);
        let h = rolling_hash(&PAYLOAD);
        assert_eq!(
            resolve_hashed(&code, &[(0x27_0000, 8, h)]).unwrap(),
            vec![at]
        );
    }
}
