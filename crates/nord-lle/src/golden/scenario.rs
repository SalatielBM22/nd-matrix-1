//! The fixed list of golden scenarios. A scenario names the chips that are loaded (a subset of
//! `load::SLOTS`), the keys played and, for a chip the engine does not drive yet, what blocks it.
//!
//! The ARM firmware decides which chip a key sounds on (the program it boots with), so a scenario
//! cannot force a chip to play. What it fixes is the input: the loaded chips and the note
//! script. Whether a stream was driven is reported next to its digest (`StreamDigest::silent`),
//! so a pinned digest of silence is never mistaken for audio.

use nord_core::lle_io::{LleEvent, Pedal};

/// One golden scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenario {
    pub name: &'static str,
    /// Chip names (`load::SLOTS` field 5) to load; every other slot is left out.
    pub chips: &'static [&'static str],
    /// Notes played on channel 0 (on at 1/8 of the run, off at 5/8; each note 1 tick later).
    pub notes: &'static [u8],
    /// `Some(why)` when the engine cannot drive this scenario yet: it is listed, not run.
    pub pending: Option<&'static str>,
    /// File under `DIR/arm/` with the ARM EEPROM image (the stored program) this scenario boots
    /// with, made by `tools/make_program_eeprom.py`. `None`, or a file the directory lacks, boots
    /// the directory's own `arm/eeprom.bin`; the file name and bytes enter the fingerprint.
    pub eeprom: Option<&'static str>,
    /// File under `DIR/arm/` with one `.nsmp4` bound to the SAMPLE-flagged synth layers after the
    /// boot (`sample_bind::bind_samples`). Without it the ARM never starts a sample voice and the
    /// SY stays silent (`golden-audio.md` s7); a directory without the file runs unbound.
    pub sample: Option<&'static str>,
    /// File under `DIR/arm/` with one whole piano `.npno`: served to the ARM library and selected
    /// on piano layer A after the boot (`ArmHost::bind_piano`, `sound_bind`), and served to the SMP
    /// chip as its flash (`LleEngine::bind_smp`, the page refill). Without it the ARM has no piano
    /// object and the SMP gets no voice; a directory without the file runs unbound.
    pub piano: Option<&'static str>,
    /// Opt-in (`lle_golden --sustain`, [`Scenario::with_sustain`]): the sustain pedal (CC 64) goes
    /// down before the notes and up after their note-offs. `false` in every pinned scenario, so
    /// the default pins and fingerprints do not change.
    pub sustain: bool,
    /// Note-on velocity (`lle_golden --velocity`, [`Scenario::with_velocity`]). Every pinned
    /// scenario uses [`DEFAULT_VELOCITY`] (100).
    pub velocity: u8,
}

/// Default note-on velocity for all golden scenarios.
pub const DEFAULT_VELOCITY: u8 = 100;

/// The stand-in sample the SAMPLE scenarios bind (any `.nsmp4` of the factory backup, extracted
/// by hand into `DIR/arm/`; never committed, D20).
pub const SAMPLE_FILE: &str = "sample.nsmp4";

/// The piano the `smp-key` scenario binds: any factory `.npno` whole (the loader reads the header
/// tables, the SMP flash feed reads the audio pages), extracted by hand into `DIR/arm/`; never
/// committed (D20).
pub const PIANO_FILE: &str = "piano.npno";

/// A program that recalls a piano ("Astoria Grand", the factory program the default EEPROM
/// recalls), made with `tools/make_program_eeprom.py`.
pub const PIANO_EEPROM: &str = "eeprom-piano.bin";

/// A program that recalls a SAMPLE layer, so the ARM addresses SY and SMP (OS v1.66 boot and
/// "Acoustic Guitar" recall: SY 300 and SMP 1,540 messages, `arm_dsp_live`, 2026-11-30).
pub const SAMPLE_EEPROM: &str = "eeprom-sample.bin";

/// A program with an organ and an effect ("B3 Old Forest"): the organ sounds on PNO core 1 and
/// FX Core1 passes it (`lle4-live-audio.md` s3, peak 0.0150 at the host). The factory EEPROM
/// recalls a piano, which needs the SMP chip and the piano library the ARM cannot read, so no
/// chip sounds with it.
pub const ORGAN_EEPROM: &str = "eeprom-organ.bin";

impl Scenario {
    /// This scenario with another note script (`lle_golden --notes`). The slice is leaked: a CLI
    /// run builds a handful of these and exits.
    pub fn with_notes(&self, notes: &[u8]) -> Scenario {
        Scenario {
            notes: Box::leak(notes.to_vec().into_boxed_slice()),
            ..*self
        }
    }
}

const FX: [&str; 2] = ["fx1", "fx2"];

/// Every scenario, in report order.
///
/// ASSUMED: the chip subsets follow the default routing of `load::default_routes` (sources into
/// `fx1`, `fx2`, host). `sy-key` and `smp-key` run since PR 728 (ISR jobs) and the boot stream of
/// `fw.rs`; a scenario that cannot run yet is listed as pending, never omitted quietly.
pub const SCENARIOS: [Scenario; 6] = [
    Scenario {
        name: "idle",
        chips: &[],
        notes: &[],
        pending: None,
        eeprom: None,
        sample: None,
        piano: None,
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
    Scenario {
        name: "pno-key",
        chips: &["pno1", "pno2", FX[0], FX[1]],
        notes: &[60],
        pending: None,
        eeprom: Some(ORGAN_EEPROM),
        sample: None,
        piano: None,
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
    Scenario {
        name: "org-key",
        chips: &["org2", FX[0], FX[1]],
        notes: &[60],
        pending: None,
        eeprom: None,
        sample: None,
        piano: None,
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
    Scenario {
        name: "fx-chain",
        chips: &[],
        notes: &[48, 60, 67],
        pending: None,
        eeprom: Some(ORGAN_EEPROM),
        sample: None,
        piano: None,
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
    Scenario {
        name: "sy-key",
        chips: &["sy", FX[0], FX[1]],
        notes: &[60],
        pending: None,
        eeprom: Some(SAMPLE_EEPROM),
        sample: Some(SAMPLE_FILE),
        piano: None,
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
    Scenario {
        name: "smp-key",
        chips: &["smp", FX[0], FX[1]],
        notes: &[60],
        pending: None,
        eeprom: Some(PIANO_EEPROM),
        sample: None,
        piano: Some(PIANO_FILE),
        sustain: false,
        velocity: DEFAULT_VELOCITY,
    },
];

/// The scenario called `name`.
pub fn find(name: &str) -> Option<&'static Scenario> {
    SCENARIOS.iter().find(|s| s.name == name)
}

impl Scenario {
    /// `true` when chip `name` is part of the scenario (an empty list loads every chip).
    pub fn loads(&self, name: &str) -> bool {
        self.chips.is_empty() || self.chips.contains(&name)
    }

    /// This scenario with the sustain pedal script (`lle_golden --sustain`).
    pub fn with_sustain(&self) -> Scenario {
        Scenario {
            sustain: true,
            ..*self
        }
    }

    /// This scenario with another note-on velocity (`lle_golden --velocity`).
    pub fn with_velocity(&self, velocity: u8) -> Scenario {
        Scenario { velocity, ..*self }
    }

    /// `(tick, event)` in tick order for a run of `ticks` ticks: note on at `ticks / 8`, off at
    /// `5 * ticks / 8`, each following note one tick later. With `sustain` the pedal goes down
    /// (CC 64 = 127) at `ticks / 16` and up (CC 64 = 0) at `3 * ticks / 4`; the script is empty
    /// for a scenario without notes (a pedal alone proves nothing).
    pub fn events(&self, ticks: u64) -> Vec<(u64, LleEvent)> {
        let (on, off) = (ticks / 8, 5 * ticks / 8);
        let mut v = Vec::new();
        for (i, &note) in self.notes.iter().enumerate() {
            let i = i as u64;
            v.push((
                on + i,
                LleEvent::NoteOn {
                    channel: 0,
                    note,
                    velocity: self.velocity,
                },
            ));
            v.push((
                off + i,
                LleEvent::NoteOff {
                    channel: 0,
                    note,
                    velocity: 0,
                },
            ));
        }
        if self.sustain && !self.notes.is_empty() {
            for (tick, value) in [(ticks / 16, 127), (3 * ticks / 4, 0)] {
                v.push((
                    tick,
                    LleEvent::Pedal {
                        channel: 0,
                        pedal: Pedal::Sustain,
                        value,
                    },
                ));
            }
        }
        v.sort_by_key(|e| e.0);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_notes_replaces_only_the_note_script() {
        let b = SCENARIOS[1].with_notes(&[48, 72]);
        assert_eq!(b.notes, &[48, 72]);
        assert_eq!(
            (b.name, b.chips, b.eeprom),
            (SCENARIOS[1].name, SCENARIOS[1].chips, SCENARIOS[1].eeprom)
        );
    }

    #[test]
    fn names_are_unique_and_the_requested_scenarios_exist() {
        for (i, s) in SCENARIOS.iter().enumerate() {
            assert!(
                SCENARIOS[i + 1..].iter().all(|o| o.name != s.name),
                "{}",
                s.name
            );
            assert_eq!(find(s.name), Some(s));
        }
        for n in [
            "idle", "pno-key", "org-key", "fx-chain", "sy-key", "smp-key",
        ] {
            assert!(find(n).unwrap().pending.is_none(), "{n} runs today");
        }
        assert!(find("nope").is_none());
    }

    #[test]
    fn the_program_of_each_scenario_is_named_by_what_can_sound() {
        for s in &SCENARIOS {
            let want = match s.name {
                "sy-key" => Some(SAMPLE_EEPROM),
                "smp-key" => Some(PIANO_EEPROM),
                // the factory EEPROM recalls a piano: no chip sounds without the piano library
                "pno-key" | "fx-chain" => Some(ORGAN_EEPROM),
                _ => None,
            };
            assert_eq!(s.eeprom, want, "{}", s.name);
        }
    }

    #[test]
    fn only_sy_key_binds_a_sample() {
        for s in &SCENARIOS {
            let want = (s.name == "sy-key").then_some(SAMPLE_FILE);
            assert_eq!(s.sample, want, "{}", s.name);
        }
    }

    #[test]
    fn only_smp_key_binds_a_piano() {
        for s in &SCENARIOS {
            let want = (s.name == "smp-key").then_some(PIANO_FILE);
            assert_eq!(s.piano, want, "{}", s.name);
        }
    }

    #[test]
    fn chip_subsets_name_real_slots() {
        for s in &SCENARIOS {
            for c in s.chips {
                assert!(
                    crate::load::SLOTS.iter().any(|slot| slot.5 == *c),
                    "{}: {c}",
                    s.name
                );
            }
        }
        assert!(find("idle").unwrap().loads("sy"));
        assert!(find("pno-key").unwrap().loads("pno1") && !find("pno-key").unwrap().loads("org2"));
    }

    #[test]
    fn events_are_ordered_paired_and_scale_with_the_run_length() {
        assert!(find("idle").unwrap().events(800).is_empty());
        let e = find("fx-chain").unwrap().events(800);
        assert_eq!(e.len(), 6);
        assert!(e.windows(2).all(|w| w[0].0 <= w[1].0));
        assert_eq!(e[0].0, 100);
        assert!(matches!(e[0].1, LleEvent::NoteOn { note: 48, .. }));
        assert_eq!(e.last().unwrap().0, 502);
        let ons = e
            .iter()
            .filter(|x| matches!(x.1, LleEvent::NoteOn { .. }))
            .count();
        assert_eq!(ons, 3);
    }

    #[test]
    fn the_sustain_script_is_opt_in_and_brackets_the_notes() {
        assert!(
            SCENARIOS.iter().all(|s| !s.sustain),
            "no pinned scenario sets it"
        );
        let base = find("fx-chain").unwrap();
        assert!(!base
            .events(800)
            .iter()
            .any(|e| matches!(e.1, LleEvent::Pedal { .. })));
        let e = base.with_sustain().events(800);
        assert_eq!(e.len(), 8);
        assert!(e.windows(2).all(|w| w[0].0 <= w[1].0));
        let pedals: Vec<_> = e
            .iter()
            .filter_map(|x| match x.1 {
                LleEvent::Pedal {
                    pedal: Pedal::Sustain,
                    value,
                    ..
                } => Some((x.0, value)),
                _ => None,
            })
            .collect();
        assert_eq!(pedals, vec![(50, 127), (600, 0)]);
        // down before the first note-on (tick 100), up after the last note-off (tick 502)
        assert!(pedals[0].0 < 100 && pedals[1].0 > 502);
        // a scenario without notes gets no pedal
        assert!(find("idle").unwrap().with_sustain().events(800).is_empty());
    }

    #[test]
    fn the_velocity_is_opt_in_and_defaults_to_100() {
        assert!(SCENARIOS.iter().all(|s| s.velocity == DEFAULT_VELOCITY));
        let base = find("smp-key").unwrap();
        let e = base.with_velocity(32).events(800);
        assert_eq!(e.len(), 2);
        assert!(matches!(
            e[0].1,
            LleEvent::NoteOn {
                note: 60,
                velocity: 32,
                ..
            }
        ));
        assert!(matches!(
            e[1].1,
            LleEvent::NoteOff {
                note: 60,
                velocity: 0,
                ..
            }
        ));
    }
}
