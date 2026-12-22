//! The Vox and Farfisa vibrato types of a program. The organ block stores one type per model
//! family; [`OrganPresetDecoded::vibrato_type`] is the B3 one.
//!
//! VERIFIED: bits 130 (3 bits, B3), 133 (2 bits, Vox) and 135 (2 bits, Farfisa) of the organ
//! block are what the firmware holds in edits `0x168`, `0x169` and `0x16A` after it recalls the
//! program: three patched programs, `tools/arm_vibrato_types.py`
//! (`docs/research/organ-vibrato-types.md`).

use super::organ_preset::OrganPresetDecoded;
use super::BitReader;
use crate::organ::ScannerMode;

const VOX_BIT: usize = 133;
const FARFISA_BIT: usize = 135;

impl OrganPresetDecoded {
    fn two_bits(&self, pos: usize) -> Option<u8> {
        // checked first: the reader's out of range error allocates, and a program load runs on
        // the audio thread
        if self.raw_payload.len() * 8 < pos + 2 {
            return None;
        }
        let mut r = BitReader::new(&self.raw_payload);
        r.set_bit_pos(pos).ok()?;
        r.read_bits(2).ok().map(|v| v as u8)
    }

    /// Stored Vox vibrato type `0..=2` (V1, V2, V3); `None` without a stored payload.
    pub fn vox_vibrato_type(&self) -> Option<u8> {
        self.two_bits(VOX_BIT).map(|v| v.min(2))
    }

    /// Stored Farfisa vibrato type `0..=3`; `None` without a stored payload. The engine does not
    /// use it: the order of the four Farfisa types is not established.
    pub fn farfisa_vibrato_type(&self) -> Option<u8> {
        self.two_bits(FARFISA_BIT)
    }

    /// Mode of a Vox layer from the stored Vox type.
    pub fn vox_scanner_mode(&self, layer_vibrato_on: bool) -> Option<ScannerMode> {
        let t = self.vox_vibrato_type()?;
        Some(match (layer_vibrato_on, t) {
            (false, _) => ScannerMode::Off,
            (true, 0) => ScannerMode::V1,
            (true, 1) => ScannerMode::V2,
            (true, _) => ScannerMode::V3,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_bits(b3: u8, vox: u8, farfisa: u8) -> OrganPresetDecoded {
        let mut raw = vec![0; OrganPresetDecoded::PAYLOAD_LEN];
        let v = u32::from(b3) << 4 | u32::from(vox) << 2 | u32::from(farfisa);
        for i in 0..7 {
            let pos = 130 + i;
            if v >> (6 - i) & 1 == 1 {
                raw[pos / 8] |= 0x80 >> (pos % 8);
            }
        }
        OrganPresetDecoded {
            raw_payload: raw,
            ..Default::default()
        }
    }

    #[test]
    fn each_field_is_read_from_its_own_bits() {
        let p = with_bits(5, 1, 3);
        assert_eq!(p.vox_vibrato_type(), Some(1));
        assert_eq!(p.farfisa_vibrato_type(), Some(3));
        assert_eq!(p.vox_scanner_mode(true), Some(ScannerMode::V2));
        assert_eq!(p.vox_scanner_mode(false), Some(ScannerMode::Off));
        let q = with_bits(0, 2, 0);
        assert_eq!(q.vox_scanner_mode(true), Some(ScannerMode::V3));
        assert_eq!(q.farfisa_vibrato_type(), Some(0));
    }

    #[test]
    fn a_program_without_a_payload_has_no_stored_type() {
        let p = OrganPresetDecoded {
            raw_payload: Vec::new(),
            ..Default::default()
        };
        assert_eq!(p.vox_vibrato_type(), None);
        assert_eq!(p.vox_scanner_mode(true), None);
    }

    #[test]
    fn packing_keeps_the_stored_types() {
        let p = with_bits(2, 1, 2);
        let out = OrganPresetDecoded::unpack(&p.pack().unwrap()).unwrap();
        assert_eq!(out.vox_vibrato_type(), Some(1));
        assert_eq!(out.farfisa_vibrato_type(), Some(2));
    }
}
