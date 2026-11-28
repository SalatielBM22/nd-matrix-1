//! Firmware fields of a Synth layer that `SynthLayerDecoded` does not decode, read straight from
//! the packed Synth block (`SynthPresetDecoded::pack` keeps every undecoded bit of the stored
//! payload). Offsets are the firmware order chain of `tools/ns4_fw_order_check.py`
//! (`Buffer_kSynLay` / `Buffer_kSynSnd`, VERIFIED order and width, 0 problems), relative to the
//! `0x32` Layer block (`248 + 408 i`) and the `0x2F` Sound block (`1472 + 384 i`).

use super::facts::Fact;
use nord_core::cbin::BitReader;
use nord_core::synth::SynthOscMode;

/// First bit of the `0x32` Layer block of layer `i` in the Synth block payload.
pub const LAYER_BASE: usize = 248;
/// Layer block stride in bits.
pub const LAYER_STRIDE: usize = 408;
/// First bit of the `0x2F` Sound block of layer `i`.
pub const SOUND_BASE: usize = 1472;
/// Sound block stride in bits.
pub const SOUND_STRIDE: usize = 384;

/// `(key, block, bit offset, width)` of the undecoded fields; `block` is `L` (layer) or `S` (sound).
/// VERIFIED: names, order and widths = firmware name tables (`tools/ns4_fw_order_check.py`);
/// `kSmpTimbre` is 1 bit in the firmware edit table (`arm-edit-params.csv` row 384), 2 bits are
/// read here so a stray bit shows up.
const FIELDS: [(&str, char, usize, usize, bool); 5] = [
    ("raw.pstick_enable", 'L', 66, 1, false),
    ("raw.pitch_stick_range", 'L', 67, 4, false),
    ("raw.kb_hold_layer", 'L', 134, 1, false),
    ("raw.smp_dynamic", 'S', 125, 2, true),
    ("raw.smp_timbre", 'S', 354, 2, true),
];

/// Facts of layer `i` read from the packed Synth block `packed`; the two sample fields are only
/// reported for SAMPLES layers. Fields past the end of a short buffer are skipped.
pub fn raw_layer_facts(packed: &[u8], i: usize, mode: SynthOscMode) -> Vec<Fact> {
    let mut out = Vec::new();
    for (key, block, off, width, sample_only) in FIELDS {
        if sample_only && mode != SynthOscMode::Sample {
            continue;
        }
        let base = if block == 'L' {
            LAYER_BASE + LAYER_STRIDE * i
        } else {
            SOUND_BASE + SOUND_STRIDE * i
        };
        let mut r = BitReader::new(packed);
        if r.set_bit_pos(base + off).is_err() {
            continue;
        }
        if let Ok(v) = r.read_bits(width) {
            out.push((key.to_owned(), v.to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::BitWriter;

    fn put(buf: &mut [u8], pos: usize, bits: usize, v: u32) {
        let mut w = BitWriter::new(buf);
        w.set_bit_pos(pos).unwrap();
        w.write_bits(v, bits).unwrap();
    }

    fn get<'a>(f: &'a [Fact], k: &str) -> Option<&'a str> {
        f.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn fields_are_read_at_their_block_relative_offsets_per_layer() {
        let mut buf = vec![0u8; 400];
        put(&mut buf, LAYER_BASE + LAYER_STRIDE + 67, 4, 7);
        put(&mut buf, SOUND_BASE + SOUND_STRIDE * 2 + 125, 2, 2);
        let l1 = raw_layer_facts(&buf, 1, SynthOscMode::Sample);
        assert_eq!(get(&l1, "raw.pitch_stick_range"), Some("7"));
        assert_eq!(get(&l1, "raw.smp_dynamic"), Some("0"));
        let l2 = raw_layer_facts(&buf, 2, SynthOscMode::Sample);
        assert_eq!(get(&l2, "raw.smp_dynamic"), Some("2"));
    }

    #[test]
    fn sample_fields_are_skipped_for_other_oscillators_and_short_buffers() {
        let buf = vec![0u8; 400];
        let f = raw_layer_facts(&buf, 0, SynthOscMode::Analog);
        assert!(get(&f, "raw.smp_dynamic").is_none());
        assert_eq!(get(&f, "raw.pstick_enable"), Some("0"));
        let short = raw_layer_facts(&[0u8; 8], 0, SynthOscMode::Sample);
        assert!(short.is_empty());
    }
}
