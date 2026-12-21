//! Opt-in key script of a golden run (`NS4_LLE_KEYS`), default off.
//!
//! `NS4_LLE_KEYS=NOTE:VEL:ON_TICK:OFF_TICK[:REL][,...]` (note 0..=127, velocity 1..=127, ARM tick,
//! optional release velocity 0..=127, default 0 like the scenario script) replaces the scenario's
//! fixed note script (velocity 100) with these key presses. Each press goes to the firmware as the
//! three MIDI bytes of `lle_io` on the UART2 receive path (`input::event_midi`), so the firmware
//! itself turns the key into its DSP messages. UART2 is a MIDI parser, not a keybed scanner
//! (`docs/research/keybed-link.md`, `docs/research/lle-keybed-uart2.md`); the frame is plain MIDI.
//! Other events of the scenario (pedals, CCs) are kept. No pinned scenario sets it.
use nord_core::lle_io::LleEvent;

/// One parsed key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub note: u8,
    pub velocity: u8,
    pub on_tick: u64,
    pub off_tick: u64,
    pub release: u8,
}

/// Most key presses one run takes (an experiment aid, not a performance script).
pub const MAX_KEYS: usize = 64;

/// Parses the `NS4_LLE_KEYS` text; an error names the bad item.
pub fn parse(spec: &str) -> Result<Vec<Key>, String> {
    let keys = parse_items(spec)?;
    if keys.len() > MAX_KEYS {
        return Err(format!(
            "NS4_LLE_KEYS: {} keys, at most {MAX_KEYS}",
            keys.len()
        ));
    }
    Ok(keys)
}

fn parse_items(spec: &str) -> Result<Vec<Key>, String> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let bad = |e: &str| format!("NS4_LLE_KEYS item {item:?}: {e}");
            let p: Vec<&str> = item.split(':').collect();
            if p.len() != 4 && p.len() != 5 {
                return Err(bad("want NOTE:VEL:ON_TICK:OFF_TICK[:REL]"));
            }
            let byte = |s: &str, what: &str, lo: u8| {
                s.parse::<u8>()
                    .ok()
                    .filter(|b| (lo..=127).contains(b))
                    .ok_or_else(|| bad(&format!("{what} must be {lo}..=127")))
            };
            let tick = |s: &str, what: &str| {
                s.parse::<u64>()
                    .map_err(|_| bad(&format!("{what} must be a number")))
            };
            let key = Key {
                note: byte(p[0], "note", 0)?,
                velocity: byte(p[1], "velocity", 1)?,
                on_tick: tick(p[2], "on tick")?,
                off_tick: tick(p[3], "off tick")?,
                release: p.get(4).map_or(Ok(0), |r| byte(r, "release", 0))?,
            };
            if key.off_tick < key.on_tick {
                return Err(bad("off tick before on tick"));
            }
            Ok(key)
        })
        .collect()
}

/// The key script of `NS4_LLE_KEYS` (none when unset).
pub fn from_env() -> Result<Vec<Key>, String> {
    match std::env::var("NS4_LLE_KEYS") {
        Ok(s) => parse(&s),
        Err(std::env::VarError::NotPresent) => Ok(vec![]),
        Err(std::env::VarError::NotUnicode(_)) => Err("NS4_LLE_KEYS is not valid Unicode".into()),
    }
}

/// `true` when `NS4_LLE_KEYS` is set to anything (even an empty or bad value): such a run is not
/// the scenario the pins describe, so `--write` refuses it.
pub fn is_set() -> bool {
    std::env::var_os("NS4_LLE_KEYS").is_some()
}

/// One warning per key whose on or off tick lies past the run of `ticks` ticks (the event never
/// reaches the ARM, so the key would silently not sound or never be released).
pub fn late_warnings(keys: &[Key], ticks: u64) -> Vec<String> {
    keys.iter()
        .filter(|k| k.on_tick >= ticks || k.off_tick >= ticks)
        .map(|k| {
            format!(
                "NS4_LLE_KEYS: note {} on {} off {} is not inside the {ticks} ticks of the run",
                k.note, k.on_tick, k.off_tick
            )
        })
        .collect()
}

/// A warning when `NS4_LLE_KEYS` and the `--velocity` flag are both given: the key script carries
/// its own velocities, so the scenario velocity (`scenario_velocity`) is not used for any note.
pub fn velocity_warning(keys: &[Key], scenario_velocity: u8) -> Option<String> {
    (!keys.is_empty() && scenario_velocity != super::scenario::DEFAULT_VELOCITY).then(|| {
        format!("NS4_LLE_KEYS replaces the notes, so --velocity {scenario_velocity} is ignored")
    })
}

/// `events` with every note on / off replaced by `keys` (channel 0), stable in tick order. An
/// empty `keys` returns `events` unchanged (default off).
pub fn replace(events: Vec<(u64, LleEvent)>, keys: &[Key]) -> Vec<(u64, LleEvent)> {
    if keys.is_empty() {
        return events;
    }
    let mut out: Vec<_> = events
        .into_iter()
        .filter(|(_, e)| !matches!(e, LleEvent::NoteOn { .. } | LleEvent::NoteOff { .. }))
        .collect();
    for k in keys {
        out.push((
            k.on_tick,
            LleEvent::NoteOn {
                channel: 0,
                note: k.note,
                velocity: k.velocity,
            },
        ));
        out.push((
            k.off_tick,
            LleEvent::NoteOff {
                channel: 0,
                note: k.note,
                velocity: k.release,
            },
        ));
    }
    out.sort_by_key(|e| e.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::event_midi;
    use nord_core::lle_io::Pedal;

    #[test]
    fn items_parse_and_bad_ones_are_errors() {
        assert_eq!(
            parse("60:32:100:900,64:127:100:900:64").unwrap(),
            vec![
                Key {
                    note: 60,
                    velocity: 32,
                    on_tick: 100,
                    off_tick: 900,
                    release: 0
                },
                Key {
                    note: 64,
                    velocity: 127,
                    on_tick: 100,
                    off_tick: 900,
                    release: 64
                },
            ]
        );
        assert_eq!(parse("").unwrap(), vec![]);
        for bad in [
            "60:32:100",
            "60:0:1:2",
            "60:128:1:2",
            "128:1:1:2",
            "60:1:9:3",
            "60:1:x:2",
            "60:1:1:2:200",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn replace_swaps_the_note_script_and_keeps_other_events() {
        let pedal = LleEvent::Pedal {
            channel: 0,
            pedal: Pedal::Sustain,
            value: 127,
        };
        let scripted = vec![
            (5, pedal),
            (
                10,
                LleEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                },
            ),
            (
                50,
                LleEvent::NoteOff {
                    channel: 0,
                    note: 60,
                    velocity: 0,
                },
            ),
        ];
        assert_eq!(replace(scripted.clone(), &[]), scripted, "default off");
        let keys = parse("48:32:20:60:64").unwrap();
        let out = replace(scripted, &keys);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], (5, pedal));
        assert_eq!(out[1].0, 20);
        assert_eq!(out[2].0, 60);
        // the wire frames are the plain MIDI bytes: velocity and release unchanged
        assert_eq!(event_midi(&out[1].1), Some(([0x90, 48, 32], 3)));
        assert_eq!(event_midi(&out[2].1), Some(([0x80, 48, 64], 3)));
    }

    #[test]
    fn more_than_the_cap_late_keys_and_a_set_variable_are_reported() {
        let many = vec!["60:1:1:2"; MAX_KEYS + 1].join(",");
        assert!(parse(&many).is_err());
        assert_eq!(parse(&many[..many.len() - 9]).unwrap().len(), MAX_KEYS);
        let ks = parse("60:1:10:20,61:1:10:3000,62:1:3000:3001").unwrap();
        let w = late_warnings(&ks, 3000);
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].contains("note 61") && w[1].contains("note 62"));
        assert!(late_warnings(&ks[..1], 3000).is_empty());
    }

    #[test]
    fn the_default_script_is_velocity_100_on_at_an_eighth_off_at_five_eighths() {
        // the documented default-equivalence claim: `60:100:ticks/8:5*ticks/8` is the scenario
        let sc = crate::golden::scenario::find("smp-key")
            .unwrap()
            .with_notes(&[60]);
        let base = sc.events(3000);
        let keys = parse("60:100:375:1875").unwrap();
        assert_eq!(replace(base.clone(), &keys), base);
        assert_eq!(base.len(), 2);
    }

    #[test]
    fn keys_win_over_the_velocity_flag_and_say_so() {
        let sc = crate::golden::scenario::find("smp-key")
            .unwrap()
            .with_velocity(32);
        let keys = parse("60:127:375:1875").unwrap();
        let out = replace(sc.events(3000), &keys);
        assert!(matches!(out[0].1, LleEvent::NoteOn { velocity: 127, .. }));
        assert!(velocity_warning(&keys, sc.velocity)
            .unwrap()
            .contains("--velocity 32"));
        assert!(velocity_warning(&keys, 100).is_none());
        assert!(velocity_warning(&[], 32).is_none());
    }
}
