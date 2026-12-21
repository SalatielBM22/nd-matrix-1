//! `cargo run --release -p nord-tools --bin sample_style_probe -- <backup.ns4b>`
//!
//! One JSON line per factory program SAMPLES layer: the multisample entry and the stored envelope
//! knobs, velocity, filter and vibrato fields. `tools/sample_style_decode.py` joins the lines with
//! the `\0sty` chunk of the same `.nsmp4` to decode the per-sample preset
//! (`docs/research/sample-style-chunk.md`). `--all` also prints the other oscillator modes, as a
//! control group. Derived numbers only: no audio or sample bytes.

use nord_core::cbin::{BitReader, CbinFile, Ns4BackupArchive, SynthLayerDecoded};
use nord_core::synth::SynthOscMode;
use serde_json::json;
use std::fs::File;

/// First bit of the `0x2F` Sound block of layer `i` in the packed Synth block, and its stride.
/// VERIFIED: `synth_usage/raw_bits.rs` (`SOUND_BASE`, `SOUND_STRIDE`, firmware order chain).
const SOUND_BASE: usize = 1472;
const SOUND_STRIDE: usize = 384;

/// `kSmpDynamic` (sound `+125`, 2 bits) and `kSmpTimbre` (`+354`, read as 2 bits) of layer `i`.
fn raw_sample_fields(packed: &[u8], i: usize) -> (Option<u32>, Option<u32>) {
    let read = |off: usize| {
        let mut r = BitReader::new(packed);
        r.set_bit_pos(SOUND_BASE + SOUND_STRIDE * i + off).ok()?;
        r.read_bits(2).ok()
    };
    (read(125), read(354))
}

/// `Edt_Syn_kOctaveShift` of layer `i`: the raw 4-bit two's complement word at `0x32` Layer
/// `+62` (`248 + 408 i`), read from the stored block (the decoder clamps to +-2).
fn raw_octave(packed: &[u8], i: usize) -> Option<i32> {
    let mut r = BitReader::new(packed);
    r.set_bit_pos(248 + 408 * i + 62).ok()?;
    let v = r.read_bits(4).ok()? as i32;
    Some(if v >= 8 { v - 16 } else { v })
}

fn layer_json(
    prog: &str,
    idx: usize,
    l: &SynthLayerDecoded,
    entry: &Option<String>,
    raw: (Option<u32>, Option<u32>),
    octave_raw: Option<i32>,
) -> serde_json::Value {
    let k = l.knobs.unwrap_or_default();
    json!({
        "program": prog, "layer": idx, "octave": l.octave, "osc_ctrl": l.detune, "waveform": format!("{:?}", l.waveform),
        "osc_category": l.osc_category, "osc_wave": l.osc_wave, "octave_raw": octave_raw, "mode": format!("{:?}", l.osc_mode), "smp_dynamic": raw.0, "smp_timbre": raw.1, "entry": entry, "sample_id": l.sample_id,
        "amp_knobs": [k.amp.attack, k.amp.decay, k.amp.release],
        "flt_knobs": [k.filter.attack, k.filter.decay, k.filter.release],
        "amp_velocity": l.amp_velocity, "filter_on": l.filter_on,
        "cutoff_hz": l.filter_cutoff_hz, "resonance": l.filter_resonance,
        "drive": l.filter_drive, "flt_env_amount": l.filter_env_amount,
        "flt_velocity": l.filter_velocity, "kb_track": l.kb_track,
        "lfo_amount": l.lfo_amount, "lfo_rate_hz": l.lfo_rate_hz,
        "vib_mode": l.vibrato_mode, "vib_rate_hz": l.vibrato_rate_hz,
        "vib_amount": l.vibrato_amount, "vib_delay_sec": l.vibrato_delay_sec,
        "env_attack_ms": l.env_attack_ms, "env_decay_ms": l.env_decay_ms,
        "env_release_ms": l.env_release_ms,
    })
}

fn main() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: sample_style_probe <backup.ns4b> [--all]")?;
    let all = std::env::args().any(|a| a == "--all");
    let archive = Ns4BackupArchive::open(&path).map_err(|e| e.to_string())?;
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    for e in archive.entries_with_ext(".ns4p") {
        let bytes = archive
            .read_entry(&mut file, &e.name)
            .map_err(|x| x.to_string())?;
        let Ok(cbin) = CbinFile::parse(&bytes) else {
            continue;
        };
        let Ok(prog) = cbin.decode_program() else {
            continue;
        };
        let refs = archive.resolve_program_sounds(&prog);
        // The stored Synth block, not `prog.synth.pack()`: the decoder clamps the octave to +-2
        // and the packer writes the clamped value back, so only the original bits are a census.
        let packed = cbin.embedded_synth_slice().unwrap_or_default().to_vec();
        let layers = [
            (&prog.synth.layer_a, &refs.synth_a),
            (&prog.synth.layer_b, &refs.synth_b),
            (&prog.synth.layer_c, &refs.synth_c),
        ];
        for (i, (l, r)) in layers.into_iter().enumerate() {
            if l.enabled && (all || l.osc_mode == SynthOscMode::Sample) {
                println!(
                    "{}",
                    layer_json(
                        &prog.name,
                        i,
                        l,
                        r,
                        raw_sample_fields(&packed, i),
                        raw_octave(&packed, i)
                    )
                );
            }
        }
    }
    Ok(())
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

    #[test]
    fn the_sample_fields_are_read_at_the_sound_block_offsets_of_their_layer() {
        let mut buf = vec![0u8; 400];
        put(&mut buf, SOUND_BASE + SOUND_STRIDE + 125, 2, 3);
        put(&mut buf, SOUND_BASE + SOUND_STRIDE + 354, 2, 1);
        assert_eq!(raw_sample_fields(&buf, 1), (Some(3), Some(1)));
        assert_eq!(raw_sample_fields(&buf, 0), (Some(0), Some(0)));
        assert_eq!(
            raw_sample_fields(&buf[..10], 0),
            (None, None),
            "short buffer"
        );
    }

    #[test]
    fn the_octave_word_is_read_signed_and_unclamped() {
        let mut buf = vec![0u8; 400];
        put(&mut buf, 248 + 408 + 62, 4, 0b1010); // -6
        put(&mut buf, 248 + 62, 4, 0b0111); // +7
        assert_eq!(raw_octave(&buf, 1), Some(-6));
        assert_eq!(raw_octave(&buf, 0), Some(7));
        assert_eq!(raw_octave(&buf[..4], 0), None);
    }

    #[test]
    fn a_layer_line_carries_the_sample_fields() {
        let l = SynthLayerDecoded::default();
        let v = layer_json("P", 2, &l, &Some("e".into()), (Some(2), None), Some(0));
        assert_eq!(v["smp_dynamic"], 2);
        assert_eq!(v["layer"], 2);
        assert_eq!(v["entry"], "e");
        assert_eq!(v["octave_raw"], 0);
    }
}
