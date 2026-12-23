//! Pedal and pitch stick laws read from the ARM firmware (D495).
//!
//! Research: `docs/research/arm-control-laws.md`. Spec: `docs/specs/midi-and-control.md`.
//! The MIDI Volume law is the default (owner OK 2026-12-22); swell and bend stay opt-in.

use super::*;
use crate::organ::{swell_word, OrganModel};

/// Which firmware control laws replace the engine's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlLaws {
    /// `--firmware-swell-law`: Organ Swell (`CC4`) follows [`organ_swell_gain`].
    pub swell: bool,
    /// MIDI Volume (`CC7`) follows [`volume_taper`]; `--legacy-volume-law` restores linear.
    pub volume: bool,
    /// `--firmware-bend-law`: pitch bend is cut to whole cents ([`bend_cents`]).
    pub bend: bool,
}

impl ControlLaws {
    /// The earlier engine laws (`--legacy-all`).
    pub const OFF: Self = Self {
        swell: false,
        volume: false,
        bend: false,
    };
}

impl Default for ControlLaws {
    /// `VERIFIED`: `volume` (`tools/arm_control_laws.py volume`). `swell` and `bend` have
    /// unverified parts (`docs/research/arm-control-laws.md` s2, s5) and stay off.
    fn default() -> Self {
        Self {
            volume: true,
            ..Self::OFF
        }
    }
}

/// MIDI positions of the knots of [`volume_taper`].
///
/// VERIFIED: the 128 words `CC7` = 0..127 writes to FX core 1 (`DM 0xC2893/4`, `0xC28A2/3`) are
/// geometric between these positions (`tools/arm_control_laws.py volume`, OS v1.66).
const TAPER_KNOT_AT: [u8; 9] = [1, 16, 32, 48, 64, 80, 96, 112, 127];

/// Linear gain at [`TAPER_KNOT_AT`].
///
/// VERIFIED: as [`TAPER_KNOT_AT`]; max error of the law over `v = 1..=127` is 2e-6 dB.
const TAPER_KNOT_GAIN: [f32; 9] = [
    0.002_312_397_6,
    0.021_134_89,
    0.062_994_115,
    0.133_859_77,
    0.236_210_93,
    0.346_457_54,
    0.503_964_54,
    0.724_436,
    1.0,
];

/// Output gain of MIDI Volume `v`: 0 at 0, 1 at 127, geometric between the knots.
pub fn volume_taper(v: u8) -> f32 {
    let v = v.min(127);
    if v == 0 {
        return 0.0;
    }
    let hi = TAPER_KNOT_AT
        .iter()
        .position(|&k| k >= v)
        .unwrap_or(TAPER_KNOT_AT.len() - 1);
    if TAPER_KNOT_AT[hi] == v {
        return TAPER_KNOT_GAIN[hi];
    }
    let (a, b) = (TAPER_KNOT_AT[hi - 1], TAPER_KNOT_AT[hi]);
    let t = f32::from(v - a) / f32::from(b - a);
    TAPER_KNOT_GAIN[hi - 1] * (TAPER_KNOT_GAIN[hi] / TAPER_KNOT_GAIN[hi - 1]).powf(t)
}

/// RMS of the B3 output at swell word 0 relative to swell word 1: the fixed bleed of the B3
/// processor (-20.8 dB).
///
/// EMPIRICAL: bit exact processor `0x121E2B`, key 60, one registration
/// (`b3_swell_word_scales_the_keyed_part_over_a_fixed_bleed`). That the output is linear in the
/// word over a fixed bleed is VERIFIED by the same test; the size for other keys and
/// registrations is not measured.
pub const B3_SWELL_BLEED: f32 = 0.091_031;

/// Correlation of the bleed with the keyed part, fitted to the same run (max error 0.001 dB over
/// the 128 pedal values). EMPIRICAL, as [`B3_SWELL_BLEED`].
const B3_SWELL_BLEED_CORRELATION: f32 = 0.3973;

/// B3 output gain (RMS) at swell word `w`, 1 at `w = 1`.
pub fn b3_swell_gain(w: f32) -> f32 {
    let (f, c) = (B3_SWELL_BLEED, B3_SWELL_BLEED_CORRELATION);
    let a = ((c * f) * (c * f) + 1.0 - f * f).sqrt() - c * f;
    let aw = a * w.clamp(0.0, 1.0);
    (f * f + aw * aw + 2.0 * c * f * aw).sqrt()
}

/// Organ gain of the Swell pedal at `position` (`0..=1`, taken as the MIDI value it rounds to).
///
/// VERIFIED: the ARM writes `520 v^2 / 2^23` ([`swell_word`]) to an organ swell word for `CC4`
/// = v, all 128 values bit exact (`tools/arm_control_laws.py swell`, `DM 0xB450D`). The B3
/// processor adds a bleed on top ([`b3_swell_gain`]). ASSUMED for B3: that `CC4` also reaches
/// the word that processor reads (`DM 0xB44CD`); the harness saw it written only at boot.
pub fn organ_swell_gain(model: OrganModel, position: f32) -> f32 {
    let w = swell_word(midi_value(position));
    match model {
        OrganModel::B3 => b3_swell_gain(w),
        _ => w,
    }
}

/// Pitch offset in cents of a stick position `norm` (`-1..=1`, `(value - 8192) / 8192`) with a
/// bend range of `semitones` (negative inverts).
///
/// VERIFIED: the step word of a sounding piano voice follows `floor((value - 8192) * 200 / 8192)`
/// cents over 68 bend values, up raising the pitch (`tools/arm_control_laws.py bend`). ASSUMED:
/// the same floor for the Synth layers and the other ranges (only the piano, range 2, was run).
pub fn bend_cents(norm: f32, semitones: i8) -> f32 {
    (norm * f32::from(semitones) * 100.0).floor()
}

/// The MIDI value a normalised pedal position stands for.
fn midi_value(position: f32) -> u8 {
    (position.clamp(0.0, 1.0) * 127.0).round() as u8
}

impl Stage4Engine {
    /// Gain of the two Organ layers from the Swell pedal, by the law in force.
    pub(super) fn organ_swell_gains(&self) -> [f32; 2] {
        [self.organ_a.model, self.organ_b.model].map(|model| {
            let p = &self.pedals;
            if self.control_laws.swell && p.swell_func == SwellFunc::Swell && p.swell < 1.0 {
                organ_swell_gain(model, p.swell)
            } else {
                p.organ_swell_gain(model)
            }
        })
    }

    /// Master gain of the volume pedal / MIDI Volume, by the law in force.
    pub(super) fn master_volume_gain(&self) -> f32 {
        let linear = self.pedals.volume_gain();
        if self.control_laws.volume {
            volume_taper(midi_value(linear))
        } else {
            linear
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    fn db(a: f32, b: f32) -> f32 {
        20.0 * (a / b).log10()
    }

    #[test]
    fn volume_taper_hits_the_knots_and_interpolates_in_db() {
        assert_eq!(volume_taper(0), 0.0);
        assert_eq!(volume_taper(127), 1.0);
        assert_eq!(volume_taper(200), 1.0);
        assert_eq!(volume_taper(64), TAPER_KNOT_GAIN[4]);
        // ARM words of CC7 = 100 and 7 (docs/research/arm-control-laws.md s2)
        assert!(db(volume_taper(100), 0.551_823_3).abs() < 1e-4);
        assert!(db(volume_taper(7), 0.005_603_2).abs() < 1e-3);
        assert!((1..127).all(|v| volume_taper(v) < volume_taper(v + 1)));
        // the legacy linear law is 6.6 dB louder at half travel
        assert!((db(64.0 / 127.0, volume_taper(64)) - 6.58).abs() < 0.01);
    }

    #[test]
    fn b3_swell_keeps_a_bleed_and_is_one_at_full_travel() {
        assert!((b3_swell_gain(1.0) - 1.0).abs() < 1e-6);
        assert!((b3_swell_gain(0.0) - B3_SWELL_BLEED).abs() < 1e-7);
        // RMS ratios of the processor run at pedal 64 and 100
        assert!(db(organ_swell_gain(OrganModel::B3, 64.0 / 127.0), 0.292_195).abs() < 0.01);
        assert!(db(organ_swell_gain(OrganModel::B3, 100.0 / 127.0), 0.636_968).abs() < 0.01);
    }

    #[test]
    fn other_organ_models_take_the_swell_word() {
        for model in [OrganModel::Vox, OrganModel::Farfisa, OrganModel::Pipe1] {
            assert_eq!(organ_swell_gain(model, 0.0), 0.0);
            assert_eq!(organ_swell_gain(model, 100.0 / 127.0), swell_word(100));
        }
    }

    #[test]
    fn bend_is_cut_to_whole_cents_toward_minus_infinity() {
        let norm = |v: u16| (f32::from(v) - 8192.0) / 8192.0;
        for (value, cents) in [
            (0, -200.0),
            (256, -194.0),
            (8128, -2.0),
            (8191, -1.0),
            (8192, 0.0),
            (8193, 0.0),
            (12288, 100.0),
            (16383, 199.0),
        ] {
            assert_eq!(bend_cents(norm(value), 2), cents, "value {value}");
        }
    }

    #[test]
    fn only_the_volume_law_is_on_by_default() {
        let mut e = Stage4Engine::new(48_000.0);
        let l = e.control_laws;
        assert_eq!((l.swell, l.volume, l.bend), (false, true, false));
        e.pedals.swell = 0.5;
        e.pedals.volume = 0.5;
        assert_eq!(e.master_volume_gain(), volume_taper(64));
        let legacy = e.pedals.organ_swell_gain(e.organ_a.model);
        assert_eq!(e.organ_swell_gains(), [legacy; 2]);
        e.set_pitch_bend(PedalSource::Global, 8193);
        assert!(e.synth_a.bend_cents > 0.0);
    }

    #[test]
    fn each_switch_changes_only_its_own_law() {
        let mut e = Stage4Engine::new(48_000.0);
        e.pedals.swell = 0.5;
        e.pedals.volume = 0.5;
        e.control_laws = ControlLaws::OFF;
        assert_eq!(e.master_volume_gain(), 0.5);
        e.control_laws.volume = true;
        assert_eq!(e.master_volume_gain(), volume_taper(64));
        assert_eq!(
            e.organ_swell_gains()[0],
            e.pedals.organ_swell_gain(e.organ_a.model)
        );
        e.control_laws.swell = true;
        assert_eq!(
            e.organ_swell_gains()[0],
            organ_swell_gain(e.organ_a.model, 0.5)
        );
        e.control_laws.bend = true;
        e.set_pitch_bend(PedalSource::Global, 8193);
        assert_eq!(e.synth_a.bend_cents, 0.0);
    }

    #[test]
    fn full_travel_and_other_swell_functions_stay_neutral_with_the_laws_on() {
        let mut e = Stage4Engine::new(48_000.0);
        e.control_laws = ControlLaws {
            swell: true,
            volume: true,
            bend: true,
        };
        assert_eq!(e.organ_swell_gains(), [1.0; 2]);
        assert_eq!(e.master_volume_gain(), 1.0);
        e.pedals.swell = 0.0;
        e.pedals.swell_func = SwellFunc::Volume;
        assert_eq!(e.organ_swell_gains(), [1.0; 2]);
    }

    #[test]
    fn control_law_flags_switch_one_law_each() {
        let mut engine = Stage4Engine::new(48_000.0);
        for (o, want) in [
            (FirmwareOptions::default(), ControlLaws::default()),
            (FirmwareOptions::firmware_all(), ControlLaws::default()),
            (FirmwareOptions::legacy_all(), ControlLaws::OFF),
        ] {
            o.apply_to(&mut engine);
            assert_eq!(engine.control_laws, want);
            for name in ["swell-law", "bend-law"] {
                assert!(!o.summary().contains(name), "{name}");
            }
        }
        for (flag, name, want) in [
            ("--firmware-swell-law", "swell-law", (true, true, false)),
            (
                "--legacy-volume-law",
                "legacy-volume-law",
                (false, false, false),
            ),
            ("--firmware-bend-law", "bend-law", (false, true, true)),
        ] {
            let o = FirmwareOptions::from_args(&[flag.to_string()]).unwrap();
            let l = o.control_laws;
            assert_eq!((l.swell, l.volume, l.bend), want, "{flag}");
            assert!(o.summary().contains(name), "{}", o.summary());
            o.apply_to(&mut engine);
            assert_eq!(engine.control_laws, o.control_laws);
            FirmwareOptions::default().apply_exact(&mut engine);
            assert_eq!(engine.control_laws, ControlLaws::default());
        }
    }

    /// With every pedal and the stick at rest the laws do not change a sample.
    #[test]
    fn control_laws_leave_a_neutral_render_bit_identical() {
        let render = |args_: &[&str]| {
            let mut e = Stage4Engine::new(48_000.0);
            let args: Vec<String> = args_.iter().map(|a| a.to_string()).collect();
            FirmwareOptions::from_args(&args).unwrap().apply_to(&mut e);
            e.handle_midi(crate::midi::MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            (0..4096).map(|_| e.render_frame()).collect::<Vec<_>>()
        };
        let base = render(&[]);
        assert!(base.iter().any(|f| f[0] != 0.0));
        assert_eq!(
            base,
            render(&[
                "--firmware-swell-law",
                "--firmware-volume-law",
                "--firmware-bend-law",
            ])
        );
    }
}
