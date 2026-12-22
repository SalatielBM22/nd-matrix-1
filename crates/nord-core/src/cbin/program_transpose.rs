//! Program Transpose in the Global block (`0x2C`), bits 30..34 (OQ64).
//!
//! VERIFIED: bit 30 = `Edt_Com_kTransposeEnable` (`0xd8`), bits 31..34 = `Edt_Com_kTransposeValue`
//! (`0xd9`) as a 4-bit two's complement number. Source: the v1.66 ARM program recall of patched
//! programs (`tools/arm_program_transpose.py`), value cells read back for enable/value
//! `1/3 -> 1/+3`, `1/6 -> 1/+6`, `0/10 -> 0/-6`, `0/12 -> 0/-4`.

use super::bitstream::{BitReader, BitWriter};
use super::CbinError;

const START_BIT: usize = 30;
const VALUE_BITS: usize = 4;

/// `(enable, value)` as stored; the value is not clamped, so it packs back bit for bit.
pub(super) fn read(r: &mut BitReader) -> Result<(bool, i8), CbinError> {
    r.set_bit_pos(START_BIT)?;
    let enabled = r.read_bool()?;
    let raw = r.read_bits(VALUE_BITS)? as i8;
    Ok((enabled, if raw >= 8 { raw - 16 } else { raw }))
}

/// Inverse of [`read`].
pub(super) fn write(w: &mut BitWriter, enabled: bool, value: i8) -> Result<(), CbinError> {
    w.set_bit_pos(START_BIT)?;
    w.write_bool(enabled)?;
    w.write_bits(u32::from(value as u8 & 0x0F), VALUE_BITS)
}

#[cfg(test)]
mod tests {
    use super::super::presets::GlobalProgramDecoded;

    /// The bit patterns the firmware recall was run with.
    #[test]
    fn decodes_the_patterns_the_firmware_recalled() {
        for (enabled, raw, value) in [(true, 3, 3), (true, 6, 6), (false, 10, -6), (false, 12, -4)]
        {
            let mut block = [0u8; GlobalProgramDecoded::PAYLOAD_LEN];
            let bits: u8 = (u8::from(enabled) << 4) | raw;
            // Bits 30..34: the last two bits of byte 3 and the first three of byte 4.
            block[3] = bits >> 3;
            block[4] = bits << 5;
            let g = GlobalProgramDecoded::unpack(&block).unwrap();
            assert_eq!((g.transpose_enabled, g.transpose), (enabled, value));
        }
    }

    #[test]
    fn every_stored_pattern_packs_back_bit_for_bit() {
        for bits in 0u8..32 {
            let mut block = [0u8; GlobalProgramDecoded::PAYLOAD_LEN];
            block[0] = GlobalProgramDecoded::BLOCK_TAG;
            block[3] = bits >> 3;
            block[4] = (bits << 5) | 0x1F;
            let g = GlobalProgramDecoded::unpack(&block).unwrap();
            let out = g.pack().unwrap();
            assert_eq!(out[3..5], block[3..5], "bits {bits:05b}");
        }
    }
}
