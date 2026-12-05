//! Opt-in extra MIDI control changes of a golden run (`NS4_LLE_CC`), default off.
//!
//! `NS4_LLE_CC=CC:VALUE:TICK[,CC:VALUE:TICK...]` (decimal controller 0..=127, value 0..=127 and ARM
//! tick) adds channel 0 control changes to the scenario's event script, through the ARM MIDI path
//! like a note: the firmware turns the controller into its own words (for example CC 11, the
//! control pedal, into the swell word of the organ). An experiment aid for level questions
//! (`docs/research/lle-amp-stage.md`); no pinned scenario sets it.
use nord_core::lle_io::LleEvent;

/// One parsed `NS4_LLE_CC` item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cc {
    pub controller: u8,
    pub value: u8,
    pub tick: u64,
}

/// Parses the `NS4_LLE_CC` text; an error names the bad item.
pub fn parse(spec: &str) -> Result<Vec<Cc>, String> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let bad = |e: &str| format!("NS4_LLE_CC item {item:?}: {e}");
            let p: Vec<&str> = item.split(':').collect();
            let [c, v, t] = p[..] else {
                return Err(bad("want CC:VALUE:TICK"));
            };
            let byte = |s: &str, what: &str| {
                s.parse::<u8>()
                    .ok()
                    .filter(|b| *b <= 127)
                    .ok_or_else(|| bad(&format!("{what} must be 0..=127")))
            };
            Ok(Cc {
                controller: byte(c, "controller")?,
                value: byte(v, "value")?,
                tick: t.parse().map_err(|_| bad("tick must be a number"))?,
            })
        })
        .collect()
}

/// The control changes of `NS4_LLE_CC` (none when unset).
pub fn from_env() -> Result<Vec<Cc>, String> {
    std::env::var("NS4_LLE_CC").map_or(Ok(vec![]), |s| parse(&s))
}

/// `events` plus `extra` as channel 0 control changes, stable in tick order (an extra at the same
/// tick as an existing event comes after it).
pub fn merge(mut events: Vec<(u64, LleEvent)>, extra: &[Cc]) -> Vec<(u64, LleEvent)> {
    events.extend(extra.iter().map(|c| {
        (
            c.tick,
            LleEvent::ControlChange {
                channel: 0,
                controller: c.controller,
                value: c.value,
            },
        )
    }));
    events.sort_by_key(|e| e.0);
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_parse_and_bad_ones_are_errors() {
        assert_eq!(
            parse("11:127:3000,64:0:5").unwrap(),
            vec![
                Cc {
                    controller: 11,
                    value: 127,
                    tick: 3000
                },
                Cc {
                    controller: 64,
                    value: 0,
                    tick: 5
                }
            ]
        );
        assert_eq!(parse("").unwrap(), vec![]);
        for bad in ["11:127", "128:0:1", "11:200:1", "x:1:1", "11:1:t"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn merge_keeps_tick_order_and_existing_events_first() {
        let on = LleEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        };
        let out = merge(
            vec![(10, on), (50, LleEvent::Nop)],
            &[Cc {
                controller: 11,
                value: 127,
                tick: 10,
            }],
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].1, on);
        assert!(matches!(
            out[1].1,
            LleEvent::ControlChange {
                controller: 11,
                value: 127,
                ..
            }
        ));
        assert_eq!(out[2].0, 50);
        assert_eq!(merge(vec![(1, on)], &[]), vec![(1, on)]);
    }
}
