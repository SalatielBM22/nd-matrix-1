//! Cross-parameter facts of one sounding Synth layer: the oscillator mode joined with the
//! parameter whose engine support depends on it (unison, filter type, arpeggiator, voice mode,
//! LFO destination, oscillator envelope target). A single-parameter histogram hides that, for
//! example, Unison on a SAMPLES layer is a different code path than on an ANALOG layer.

use super::facts::Fact;
use nord_core::cbin::SynthLayerDecoded;

/// Oscillator mode and filter state label, e.g. `Analog/type3/on`.
fn filter_label(l: &SynthLayerDecoded) -> String {
    let raw = l.raw.map_or(u8::MAX, |r| r.filter_type);
    let on = if l.filter_on { "on" } else { "off" };
    format!("type{raw}/{on}")
}

/// The combination facts of `l`, each keyed `combo.<what>` with the oscillator mode first.
pub fn combo_facts(l: &SynthLayerDecoded) -> Vec<Fact> {
    let mode = format!("{:?}", l.osc_mode);
    let mut out = vec![
        (
            "combo.osc_unison".to_owned(),
            format!("{mode}/u{}", l.unison),
        ),
        (
            "combo.osc_filter".to_owned(),
            format!("{mode}/{}", filter_label(l)),
        ),
    ];
    if l.arp_enabled {
        out.push((
            "combo.osc_arp".to_owned(),
            format!("{mode}/arp{}", l.arp.mode),
        ));
    }
    if l.mono || l.legato {
        let v = if l.legato { "legato" } else { "mono" };
        out.push(("combo.osc_voice".to_owned(), format!("{mode}/{v}")));
    }
    let lfo = format!("{:?}", l.lfo_dest);
    if lfo != "Off" && l.lfo_amount >= 0.05 {
        out.push(("combo.osc_lfo".to_owned(), format!("{mode}/{lfo}")));
    }
    if l.osc_env_amount.abs() >= 0.005 {
        let t = if l.osc_env_to_pitch {
            "pitch"
        } else {
            "osc_ctrl"
        };
        out.push(("combo.osc_oscenv".to_owned(), format!("{mode}/{t}")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::synth::{LfoDestination, SynthOscMode};

    fn get<'a>(f: &'a [Fact], k: &str) -> Option<&'a str> {
        f.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn unison_and_filter_are_joined_with_the_oscillator_mode() {
        let l = SynthLayerDecoded {
            osc_mode: SynthOscMode::Sample,
            unison: 2,
            filter_on: false,
            ..SynthLayerDecoded::default()
        };
        let f = combo_facts(&l);
        assert_eq!(get(&f, "combo.osc_unison"), Some("Sample/u2"));
        assert_eq!(get(&f, "combo.osc_filter"), Some("Sample/type255/off"));
        assert!(get(&f, "combo.osc_arp").is_none());
    }

    #[test]
    fn arp_voice_lfo_and_oscenv_facts_appear_only_when_active() {
        let l = SynthLayerDecoded {
            osc_mode: SynthOscMode::Analog,
            arp_enabled: true,
            legato: true,
            lfo_dest: LfoDestination::OscCtrl,
            lfo_amount: 0.4,
            osc_env_amount: -0.5,
            osc_env_to_pitch: true,
            ..SynthLayerDecoded::default()
        };
        let f = combo_facts(&l);
        assert_eq!(get(&f, "combo.osc_arp"), Some("Analog/arp0"));
        assert_eq!(get(&f, "combo.osc_voice"), Some("Analog/legato"));
        assert_eq!(get(&f, "combo.osc_lfo"), Some("Analog/OscCtrl"));
        assert_eq!(get(&f, "combo.osc_oscenv"), Some("Analog/pitch"));
        let quiet = combo_facts(&SynthLayerDecoded {
            lfo_dest: LfoDestination::Off,
            ..SynthLayerDecoded::default()
        });
        assert!(get(&quiet, "combo.osc_lfo").is_none());
    }
}
