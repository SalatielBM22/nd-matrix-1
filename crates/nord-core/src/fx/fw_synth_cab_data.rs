//! Where the synth units' amp cabinet words sit in the ARM image of the user's OS update, and how
//! they are read.
//!
//! The synth FX units run routine `0x122B1D` at twice the DSP frame rate with their own cabinet
//! words (`docs/research/fx-synth-cabinet.md`). The words are firmware data, so they are read at run
//! time from the user's own update file and never tracked (D128). Each table is named by its OS
//! v1.66 offset and a hash of its content (D318), so another version that holds the same words is
//! read too.

use crate::dsp_image::resolve_hashed;

/// Load address of `bank0_CODE` (literal pool pointers are `LOAD_BASE + offset`).
///
/// VERIFIED: the pointers beside the gains equal `LOAD_BASE + bank offset` in OS v1.66 and v1.68,
/// checked by `NS4_WAVE_TABLES=<update file> cargo test -p nord-core synth_cab`, exact.
const LOAD_BASE: u32 = 0xC000_0000;
/// Biquad sections of one cabinet.
///
/// VERIFIED: the routine's equation with 12 sections matches the oracle
/// (`tools/fx_synth_cabinet.py verify`, `-108 dB` or better for JC and Small).
pub(super) const SECTIONS: usize = 12;
/// VERIFIED: the sections are packed `b0 b1 a1 b2 a2`, 12 per cabinet (60 words), equal to the
/// words the type switch sends to the synth unit (`tools/fx_synth_cabinet.py check`).
const BANK_BYTES: usize = SECTIONS * 5 * 4;

/// The tables of one cabinet.
#[derive(Debug, Clone, Copy)]
pub(super) struct Record {
    /// `(v1.66 offset, bytes, hash)` of the section bank.
    pub bank: (u32, usize, u64),
    /// `(v1.66 offset, bytes, hash)` of the FIR head, lag 0 first.
    pub fir: (u32, usize, u64),
    /// Frames (at `2F`) by which the input of the section cascade is delayed.
    pub delay: usize,
}

/// Twin, JC and Small, in this order.
///
/// VERIFIED: offsets and hashes = `bank0_CODE` of OS v1.66, and the same content is found at
/// `+0x3A0` in v1.68; the delays are `-c[-2] / 2` of the type switch (`-228`, `-228`, `-242`).
/// Checked by `python tools/fx_synth_cabinet.py check`, word exact.
pub(super) const RECORDS: [Record; 3] = [
    Record {
        bank: (0x44_2434, BANK_BYTES, 0x5706_adef_fbee_4cdf),
        fir: (0x44_2554, 114 * 4, 0xe567_3313_70b2_b922),
        delay: 114,
    },
    Record {
        bank: (0x44_1C0C, BANK_BYTES, 0xaff6_0b36_be99_2718),
        fir: (0x44_1D2C, 114 * 4, 0xacf9_e56c_6642_169f),
        delay: 114,
    },
    Record {
        bank: (0x44_271C, BANK_BYTES, 0xae73_6295_c2a7_c648),
        fir: (0x44_283C, 123 * 4, 0x8d9e_90f5_6222_2e42),
        delay: 121,
    },
];

/// The words of one cabinet.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CabWords {
    /// Direct response, lag 0 first.
    pub fir: Vec<f32>,
    /// Delay of the cascade input, frames at `2F`.
    pub delay: usize,
    /// Output gain of the cascade.
    pub gain: f32,
    /// `b0 b1 a1 b2 a2` per section (`y = b0 x + s1`, `s1 = b1 x - a1 y + s2`, `s2 = b2 x - a2 y`).
    pub sections: [[f32; 5]; SECTIONS],
}

fn word(code: &[u8], at: usize) -> Option<u32> {
    let b = code.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn floats(code: &[u8], at: usize, n: usize) -> Result<Vec<f32>, String> {
    (0..n)
        .map(|i| {
            word(code, at + 4 * i)
                .map(f32::from_bits)
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("synth cabinet word at {:#x} is not a number", at + 4 * i))
        })
        .collect()
}

/// The three output gains (Twin, JC, Small) from the ARM literal pool of the type switch, which
/// pairs them with pointers to the section banks.
///
/// VERIFIED: with `s`, `t`, `j` the bank offsets of Small, Twin and JC, one run of words holds
/// `[0] = gain_small`, `[1] = &s`, `[6] = &t - 8`, `[7] = gain_twin`, `[8] = gain_jc`,
/// `[9] = &j`; at `0x2055C0` in OS v1.66 and `0x205614` in v1.68. Checked by
/// `python tools/fx_synth_cabinet.py check`, word exact.
fn gains(code: &[u8], banks: [usize; 3]) -> Result<[f32; 3], String> {
    let ptr = |off: usize| LOAD_BASE.wrapping_add(off as u32);
    let [twin, jc, small] = banks;
    let want = [
        (1, ptr(small)),
        (6, ptr(twin).wrapping_sub(8)),
        (9, ptr(jc)),
    ];
    let mut found = (0..code.len().saturating_sub(40))
        .step_by(4)
        .filter(|&p| want.iter().all(|&(i, v)| word(code, p + 4 * i) == Some(v)));
    let (Some(p), None) = (found.next(), found.next()) else {
        return Err(
            "the synth cabinet gains are not where this OS version should hold them".into(),
        );
    };
    let mut out = [0.0; 3];
    for (g, i) in out.iter_mut().zip([7, 8, 0]) {
        *g = floats(code, p + 4 * i, 1)?[0];
        if !(*g > 0.0 && *g < 1.0) {
            return Err(format!("synth cabinet gain {g} is out of range"));
        }
    }
    Ok(out)
}

/// The cabinets of the `bank0_CODE` image `code`, described by `records`.
pub(super) fn read(code: &[u8], records: &[Record; 3]) -> Result<[CabWords; 3], String> {
    let ranges: Vec<_> = records.iter().flat_map(|r| [r.bank, r.fir]).collect();
    let at = resolve_hashed(code, &ranges)
        .map_err(|why| format!("synth cabinet tables not found in this OS version: {why}"))?;
    let gains = gains(code, [at[0], at[2], at[4]])?;
    let mut out = Vec::with_capacity(records.len());
    for (k, r) in records.iter().enumerate() {
        let bank = floats(code, at[2 * k], SECTIONS * 5)?;
        let sections: [[f32; 5]; SECTIONS] =
            std::array::from_fn(|s| std::array::from_fn(|i| bank[5 * s + i]));
        // a section with a pole on or outside the unit circle is not a cabinet
        if sections
            .iter()
            .any(|[_, _, a1, _, a2]| !(a2.abs() < 1.0 && a1.abs() < 1.0 + a2))
        {
            return Err("synth cabinet section is unstable".into());
        }
        out.push(CabWords {
            fir: floats(code, at[2 * k + 1], r.fir.1 / 4)?,
            delay: r.delay,
            gain: gains[k],
            sections,
        });
    }
    out.try_into()
        .map_err(|_| "synth cabinet count".to_string())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::dsp_image::rolling_hash;

    fn put(code: &mut [u8], at: usize, v: u32) {
        code[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A synthetic `bank0_CODE` with three records and the gain pool, and the records naming it.
    /// Nothing in it is firmware data.
    pub(crate) fn fixture() -> (Vec<u8>, [Record; 3]) {
        let mut code = vec![0u8; 0x4000];
        let banks = [0x100usize, 0x600, 0xB00];
        for (k, &bank) in banks.iter().enumerate() {
            for s in 0..SECTIONS {
                // one gentle resonance per section, the rest pass through
                let sec = if s == 0 {
                    [0.5f32, 0.1, -0.2 - 0.1 * k as f32, 0.05, 0.3]
                } else {
                    [1.0, 0.0, 0.0, 0.0, 0.0]
                };
                for (i, v) in sec.iter().enumerate() {
                    put(&mut code, bank + 20 * s + 4 * i, v.to_bits());
                }
            }
            for i in 0..8 {
                let v = 0.25 / (1 + i + k) as f32;
                put(&mut code, bank + 0x200 + 4 * i, v.to_bits());
            }
        }
        let pool = 0x2000;
        for (i, v) in [
            (0, 0.03f32.to_bits()),
            (1, LOAD_BASE + banks[2] as u32),
            (6, LOAD_BASE + banks[0] as u32 - 8),
            (7, 0.06f32.to_bits()),
            (8, 0.12f32.to_bits()),
            (9, LOAD_BASE + banks[1] as u32),
        ] {
            put(&mut code, pool + 4 * i, v);
        }
        let records = std::array::from_fn(|k| {
            let (bank, fir) = (banks[k], banks[k] + 0x200);
            Record {
                bank: (bank as u32, 240, rolling_hash(&code[bank..bank + 240])),
                fir: (fir as u32, 32, rolling_hash(&code[fir..fir + 32])),
                delay: 8,
            }
        });
        (code, records)
    }

    #[test]
    fn the_records_and_their_gains_are_read_from_the_image() {
        let (code, records) = fixture();
        let cabs = read(&code, &records).unwrap();
        assert_eq!(cabs.clone().map(|c| c.gain), [0.06, 0.12, 0.03]);
        assert_eq!(cabs[1].fir.len(), 8);
        assert_eq!(cabs[1].fir[0], 0.125);
        assert_eq!(cabs[2].sections[0], [0.5, 0.1, -0.4, 0.05, 0.3]);
        assert_eq!(cabs[0].delay, 8);
    }

    #[test]
    fn a_table_that_moved_is_found_by_its_content() {
        let (code, mut records) = fixture();
        records[0].fir.0 += 0x40; // wrong hint
        assert_eq!(read(&code, &records).unwrap()[0].fir[0], 0.25);
    }

    #[test]
    fn a_missing_table_a_bad_gain_or_an_unstable_section_is_refused() {
        let (code, records) = fixture();
        assert!(read(&code[..0x100], &records).is_err());
        let mut changed = code.clone();
        put(&mut changed, 0x300, 1.0f32.to_bits()); // FIR content no longer matches
        assert!(read(&changed, &records).unwrap_err().contains("not found"));
        let mut loud = code.clone();
        put(&mut loud, 0x2000, 2.0f32.to_bits());
        assert!(read(&loud, &records).unwrap_err().contains("gain"));
        let mut no_pool = code.clone();
        put(&mut no_pool, 0x2004, 0);
        assert!(read(&no_pool, &records).unwrap_err().contains("gains"));
        let mut unstable = code.clone();
        put(&mut unstable, 0x100 + 16, 1.5f32.to_bits());
        let mut r = records;
        r[0].bank.2 = rolling_hash(&unstable[0x100..0x100 + 240]);
        assert!(read(&unstable, &r).unwrap_err().contains("unstable"));
    }

    #[test]
    fn the_real_record_offsets_do_not_overlap() {
        let mut spans: Vec<(u32, u32)> = RECORDS
            .iter()
            .flat_map(|r| [r.bank, r.fir])
            .map(|(off, len, _)| (off, off + len as u32))
            .collect();
        spans.sort_unstable();
        assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0));
    }
}
