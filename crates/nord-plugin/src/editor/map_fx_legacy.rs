//! The layer-less FX commands of the modern GUI (`SetFxMod1`, `SetFxMod2`, `SetFxEq`,
//! `SetFxDelay`, `SetFxReverb`) as host parameter writes.
//!
//! The standalone applies these to **every** engine chain (`apply.rs`: `for fx in
//! engine.fx_chains.iter_mut()`), whatever the FX focus tab says. The plugin does the same, for
//! parity: each command becomes the matching [`FxEdit`] on all six FX slots (slot 0 writes the two
//! Organ chains), so the ids and plain units are exactly those of the per-slot edits.

use super::map_fx::map_fx;
use super::write::ParamWrite as W;
use nord_gui::audio::{AudioCommand, FxEdit, FxFlag, FxFloat, FX_SLOTS};

fn every_slot(out: &mut Vec<W>, edits: impl Fn(u8) -> Vec<FxEdit>) {
    for slot in 0..FX_SLOTS as u8 {
        for e in edits(slot) {
            map_fx(&e, out);
        }
    }
}

/// Writes of a layer-less FX command; `false` when `cmd` is not one.
pub(super) fn map_fx_legacy(cmd: &AudioCommand, out: &mut Vec<W>) -> bool {
    use FxFloat as F;
    let float = |slot, param, value| FxEdit::Float { slot, param, value };
    match *cmd {
        AudioCommand::SetFxMod1 { kind, rate, amount } => every_slot(out, |slot| {
            vec![
                FxEdit::Mod1Type { slot, kind },
                float(slot, F::Mod1Rate, rate),
                float(slot, F::Mod1Amount, amount),
            ]
        }),
        AudioCommand::SetFxMod2 { kind, rate, amount } => every_slot(out, |slot| {
            vec![
                FxEdit::Mod2Type { slot, kind },
                float(slot, F::Mod2Rate, rate),
                float(slot, F::Mod2Amount, amount),
            ]
        }),
        AudioCommand::SetFxEq {
            drive,
            bass,
            mid,
            mid_freq,
            treble,
        } => every_slot(out, |slot| {
            vec![
                float(slot, F::Drive, drive),
                float(slot, F::EqBass, bass),
                float(slot, F::EqMid, mid),
                float(slot, F::EqMidFreq, mid_freq),
                float(slot, F::EqTreble, treble),
            ]
        }),
        AudioCommand::SetFxDelay {
            enabled,
            feedback,
            mix,
        } => every_slot(out, |slot| {
            vec![
                FxEdit::Flag {
                    slot,
                    param: FxFlag::DelayEnabled,
                    on: enabled,
                },
                float(slot, F::DelayFeedback, feedback),
                float(slot, F::DelayMix, mix),
            ]
        }),
        AudioCommand::SetFxReverb { model, mix } => every_slot(out, |slot| {
            vec![
                FxEdit::ReverbModel { slot, model },
                float(slot, F::ReverbMix, mix),
            ]
        }),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::fx::{Mod1Type, ReverbModel};

    fn run(cmd: AudioCommand) -> Vec<W> {
        let mut out = Vec::new();
        assert!(map_fx_legacy(&cmd, &mut out));
        out
    }

    fn layers_of(w: &[W], family: &str) -> Vec<u8> {
        let mut v: Vec<u8> = w
            .iter()
            .filter(|w| w.family == family)
            .map(|w| w.layer.expect("layer"))
            .collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn delay_reaches_all_seven_layers_like_the_standalone() {
        let w = run(AudioCommand::SetFxDelay {
            enabled: true,
            feedback: 0.4,
            mix: 0.3,
        });
        for fam in ["fx_delay_on", "fx_delay_fb", "fx_delay_mix"] {
            assert_eq!(layers_of(&w, fam), [1, 2, 3, 4, 5, 6, 7], "{fam}");
        }
        assert!(
            w.contains(&W::layer("fx_delay_mix", 3, 0.3)),
            "Piano A is layer 3"
        );
    }

    #[test]
    fn mod_eq_and_reverb_use_the_fx_edit_families() {
        let w = run(AudioCommand::SetFxMod1 {
            kind: Mod1Type::Tremolo,
            rate: 4.0,
            amount: 0.5,
        });
        assert!(w.contains(&W::layer("fxsel_mod1_rate", 3, 4.0)));
        assert!(w.contains(&W::layer("fxx_mod1_amount", 7, 0.5)));
        assert_eq!(layers_of(&w, "fxsel_mod1_type").len(), 7);
        let w = run(AudioCommand::SetFxEq {
            drive: 0.5,
            bass: 3.0,
            mid: -2.0,
            mid_freq: 1000.0,
            treble: 4.0,
        });
        assert!(w.contains(&W::layer("fx_drive", 3, 0.5)));
        assert!(w.contains(&W::layer("fxx_eq_mid_freq", 3, 1000.0)));
        let w = run(AudioCommand::SetFxReverb {
            model: ReverbModel::Hall,
            mix: 0.3,
        });
        assert!(w.contains(&W::layer("fx_rev_mix", 3, 0.3)));
        assert_eq!(layers_of(&w, "fxsel_rev_model").len(), 7);
    }

    #[test]
    fn other_commands_are_not_claimed() {
        let mut out = Vec::new();
        assert!(!map_fx_legacy(
            &AudioCommand::SetMasterVolume(0.5),
            &mut out
        ));
        assert!(out.is_empty());
    }
}
