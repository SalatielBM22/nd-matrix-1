//! Voice, arpeggiator, mix and effect-chain facts of a sounding Synth layer (see `facts.rs`).

use super::facts::{bucket, morph_label, push, yes, Fact};
use nord_core::cbin::{FxDecoded, SynthLayerDecoded};

pub(super) fn voice_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    push(out, "unison", l.unison.to_string());
    push(out, "voice.mono", yes(l.mono));
    push(out, "voice.legato", yes(l.legato));
    let prio = ["none", "LO", "HI"];
    push(
        out,
        "voice.priority",
        prio.get(usize::from(l.voice_priority))
            .copied()
            .unwrap_or("?"),
    );
    push(out, "voice.glide", bucket(l.glide, &[0.05, 2.0, 5.0]));
    push(out, "arp.run", yes(l.arp_enabled));
    if l.arp_enabled {
        let mode = ["Arp", "Poly", "Gate"];
        let dir = ["UP", "DOWN", "UP/DOWN", "RANDOM"];
        push(
            out,
            "arp.mode",
            mode.get(usize::from(l.arp.mode)).copied().unwrap_or("?"),
        );
        push(
            out,
            "arp.direction",
            dir.get(usize::from(l.arp.direction))
                .copied()
                .unwrap_or("?"),
        );
        push(out, "arp.zigzag", yes(l.arp.zigzag));
        push(out, "arp.mst_clk", yes(l.arp.mst_clk));
        push(out, "arp.kb_sync", yes(l.arp.kb_sync));
        push(
            out,
            "arp.range_raw",
            bucket(f32::from(l.arp.range), &[1.0, 32.0, 64.0, 96.0]),
        );
        push(out, "arp.pattern_on", yes(l.pattern.enabled));
        push(out, "arp.pattern_stored", yes(l.pattern.is_stored()));
    }
}

pub(super) fn layer_mix_facts(l: &SynthLayerDecoded, out: &mut Vec<Fact>) {
    push(out, "layer.level", bucket(l.level, &[0.25, 0.5, 0.75]));
    push(out, "layer.level.morph", morph_label(l.level_morph));
    // The decoded pan is `raw / 127` (7 bits, program payload `+111 / +142 / +173`).
    let pan = if (l.pan - 0.5).abs() < 0.04 {
        "centre".to_owned()
    } else {
        bucket(l.pan, &[0.01, 0.25, 0.5, 0.75, 0.99])
    };
    push(out, "layer.pan", pan);
}

pub(super) fn fx_facts(fx: &FxDecoded, out: &mut Vec<Fact>) {
    if fx.mod1_enabled {
        push(out, "fx.mod1.type_raw", fx.mod1_type_raw.to_string());
    }
    if fx.mod2_enabled {
        push(out, "fx.mod2.type_raw", fx.mod2_type_raw.to_string());
    }
    if fx.amp_enabled {
        push(out, "fx.amp.type", fx.amp_type_new.to_string());
    }
    if fx.comp_enabled {
        push(out, "fx.comp", "on");
    }
    if fx.delay_enabled {
        push(out, "fx.delay.mode", fx.delay_mode.to_string());
        push(out, "fx.delay.fb_fx_type", fx.delay_fb_fx_type.to_string());
    }
    if fx.reverb_enabled {
        push(out, "fx.reverb.type_raw", fx.reverb_type_raw.to_string());
    }
    let eq = fx.eq_treble_db.abs() + fx.eq_mid_db.abs() + fx.eq_bass_db.abs();
    push(out, "fx.eq", yes(eq > 0.05));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(f: &'a [Fact], k: &str) -> Option<&'a str> {
        f.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn enabled_fx_units_report_their_type() {
        let mut fx = FxDecoded::default();
        fx.mod2_enabled = true;
        fx.mod2_type_raw = 4;
        fx.reverb_enabled = true;
        fx.reverb_type_raw = 3;
        let mut f = Vec::new();
        fx_facts(&fx, &mut f);
        assert_eq!(get(&f, "fx.mod2.type_raw"), Some("4"));
        assert_eq!(get(&f, "fx.reverb.type_raw"), Some("3"));
        assert!(get(&f, "fx.mod1.type_raw").is_none());
    }

    #[test]
    fn an_arpeggiator_that_runs_reports_mode_and_direction_and_pan_is_bucketed() {
        let mut l = SynthLayerDecoded {
            arp_enabled: true,
            pan: 0.0,
            ..SynthLayerDecoded::default()
        };
        l.arp.mode = 2;
        l.arp.direction = 3;
        let mut out = Vec::new();
        voice_facts(&l, &mut out);
        layer_mix_facts(&l, &mut out);
        assert_eq!(get(&out, "arp.mode"), Some("Gate"));
        assert_eq!(get(&out, "arp.direction"), Some("RANDOM"));
        assert_eq!(get(&out, "layer.pan"), Some("<0.01"));
    }
}
