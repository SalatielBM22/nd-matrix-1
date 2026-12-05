//! The ring content the SY unpacker would deliver for one note of an `.nsmp4` sample: the decoded
//! stroke of the zone that serves the note, scaled by `2^-6` and run through the 1-pole tail
//! `y = -c1 * x + c0 * y` per channel (`tools/sample_stream_scn.py` `ring_signal`, the same rule
//! as the `sharc-ref pcm` runs of D150). Feeds `nord_sharc::runner::pcm_feed::PcmFeed`.

use nord_core::cbin::sample::{decode_nsmp_stk_payload, parse_nsmp_chunks, Nsmp4Instrument};

/// VERIFIED: the unpacker scales the decoded samples by `2^-6` (D112, against `sample_dump`).
pub const RING_SCALE: f32 = 1.0 / 64.0;

/// Interleaved left / right ring frames for `note` / `velocity`, with the tail coefficients the ARM
/// sends in `rec + 0x20 / 0x21`.
pub fn ring_pcm(
    bytes: &[u8],
    note: u8,
    velocity: u8,
    c0: f32,
    c1: f32,
) -> Result<Vec<f32>, String> {
    let inst = Nsmp4Instrument::parse(bytes).map_err(|e| format!("{e:?}"))?;
    let zone = inst
        .zones
        .iter()
        .find(|z| {
            (z.key_low..=z.key_high).contains(&note) && (z.vel_low..=z.vel_high).contains(&velocity)
        })
        .ok_or_else(|| format!("no zone for note {note} velocity {velocity}"))?;
    let chunks = parse_nsmp_chunks(bytes).map_err(|e| format!("{e:?}"))?;
    let payload = chunks
        .iter()
        .filter(|c| &c.tag == b"\0stk" && c.payload.len() >= 4)
        .find(|c| {
            u32::from_be_bytes([c.payload[0], c.payload[1], c.payload[2], c.payload[3]])
                == zone.stroke_id
        })
        .map(|c| c.payload)
        .ok_or_else(|| format!("no stroke {}", zone.stroke_id))?;
    let dec = decode_nsmp_stk_payload(payload).map_err(|e| format!("{e:?}"))?;
    let (mut yl, mut yr) = (0f32, 0f32);
    let mut out = Vec::with_capacity(2 * dec.left.len());
    for (n, l) in dec.left.iter().enumerate() {
        let r = dec.right.as_ref().map_or(*l, |r| r[n]);
        yl = -c1 * RING_SCALE * l + c0 * yl;
        yr = -c1 * RING_SCALE * r + c0 * yr;
        out.extend([yl, yr]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_nsmp_bytes_are_an_error() {
        assert!(ring_pcm(b"nope", 60, 100, 0.5, -0.4).is_err());
    }
}
