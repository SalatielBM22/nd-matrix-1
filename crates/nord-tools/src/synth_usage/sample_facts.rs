//! Facts of the `.nsmp4` multisample behind a SAMPLES layer: zone count, velocity layering,
//! channels and loops. They show which sample-engine features the factory sounds need
//! (`docs/research/synth-fast-engine-audit.md`); no sample bytes are kept.

use super::facts::{bucket, Fact};
use nord_core::cbin::{Nsmp4DecodedStroke, Nsmp4Instrument};
use std::collections::BTreeSet;

fn fact(k: &str, v: impl Into<String>) -> Fact {
    (k.to_owned(), v.into())
}

/// Facts of one parsed instrument; `strokes` (decoded audio headers, may be empty when the audio
/// was not decoded) adds the loop and channel facts.
pub fn sample_facts(inst: &Nsmp4Instrument, strokes: &[Nsmp4DecodedStroke]) -> Vec<Fact> {
    let mut out = vec![fact(
        "sample.zones",
        bucket(inst.zones.len() as f32, &[2.0, 6.0, 21.0]),
    )];
    let ranges: BTreeSet<(u8, u8)> = inst.zones.iter().map(|z| (z.vel_low, z.vel_high)).collect();
    let layers = match ranges.len() {
        0 | 1 => "1",
        2 => "2",
        _ => "3+",
    };
    out.push(fact("sample.velocity_layers", layers));
    let partial = ranges.iter().any(|&(lo, hi)| lo > 1 || hi < 127);
    out.push(fact(
        "sample.velocity_partial_range",
        if partial { "yes" } else { "no" },
    ));
    if !strokes.is_empty() {
        let looped = strokes.iter().filter(|s| s.loop_start.is_some()).count();
        let loops = if looped == 0 {
            "one-shot"
        } else if looped == strokes.len() {
            "looped"
        } else {
            "mixed"
        };
        out.push(fact("sample.loop", loops));
        let stereo = strokes.iter().filter(|s| s.channels == 2).count();
        let ch = if stereo == 0 {
            "mono"
        } else if stereo == strokes.len() {
            "stereo"
        } else {
            "mixed"
        };
        out.push(fact("sample.channels", ch));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::{CbinHeader, CbinKind, SampleZone};

    fn zone(i: u16, lo: u8, hi: u8) -> SampleZone {
        SampleZone {
            zone_index: i,
            root_key: 60,
            key_low: 0,
            key_high: 127,
            vel_low: lo,
            vel_high: hi,
            stroke_id: u32::from(i),
        }
    }

    fn stroke(loop_start: Option<usize>, channels: u8) -> Nsmp4DecodedStroke {
        Nsmp4DecodedStroke {
            stroke_id: 0,
            root_key: 60,
            sample_rate: 48_000,
            channels,
            gain_db: 0.0,
            left: vec![],
            right: None,
            loop_start,
            loop_end: loop_start,
        }
    }

    fn instrument(zones: Vec<SampleZone>) -> Nsmp4Instrument {
        Nsmp4Instrument {
            header: CbinHeader {
                format_version: 1,
                kind: CbinKind::SampleLibrary,
                bank_index: 0,
                location_index: 0,
                category_id: 0,
                schema_id: 0,
                checksum: 0,
                reserved: [0; 18],
            },
            name: String::new(),
            author: String::new(),
            key_map: vec![],
            zones,
            strokes: vec![],
            style: None,
        }
    }

    fn get<'a>(f: &'a [Fact], k: &str) -> Option<&'a str> {
        f.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn velocity_layers_and_partial_ranges_are_detected() {
        let flat = sample_facts(&instrument(vec![zone(0, 1, 127), zone(1, 1, 127)]), &[]);
        assert_eq!(get(&flat, "sample.velocity_layers"), Some("1"));
        assert_eq!(get(&flat, "sample.velocity_partial_range"), Some("no"));
        assert!(get(&flat, "sample.loop").is_none());
        let layered = sample_facts(&instrument(vec![zone(0, 1, 63), zone(1, 64, 127)]), &[]);
        assert_eq!(get(&layered, "sample.velocity_layers"), Some("2"));
        assert_eq!(get(&layered, "sample.velocity_partial_range"), Some("yes"));
    }

    #[test]
    fn loops_and_channels_summarise_the_strokes() {
        let inst = instrument(vec![zone(0, 1, 127)]);
        let f = sample_facts(&inst, &[stroke(Some(10), 2), stroke(None, 2)]);
        assert_eq!(get(&f, "sample.loop"), Some("mixed"));
        assert_eq!(get(&f, "sample.channels"), Some("stereo"));
        let g = sample_facts(&inst, &[stroke(None, 1)]);
        assert_eq!(get(&g, "sample.loop"), Some("one-shot"));
        assert_eq!(get(&g, "sample.channels"), Some("mono"));
    }
}
