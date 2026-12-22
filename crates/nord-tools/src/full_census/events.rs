//! Event list of the census, on the ARM-tick time axis.

use super::frame_of_tick;
use nord_core::midi::MidiEvent;
use nord_core::render::TimedEvent;

/// Parses one event, `TICK:on:NOTE:VEL`, `TICK:off:NOTE`, `TICK:cc:CONTROLLER:VALUE` or
/// `TICK:bend:VALUE` (14 bit, centre 8192), the grammar of `lle_engine_run`.
pub fn parse_event(text: &str) -> Result<TimedEvent, String> {
    let bad = || format!("bad event {text:?}");
    let f: Vec<&str> = text.split(':').collect();
    let number = |i: usize, max: u64| -> Result<u64, String> {
        let v: u64 = f.get(i).and_then(|v| v.parse().ok()).ok_or_else(bad)?;
        (v <= max).then_some(v).ok_or_else(bad)
    };
    let tick = number(0, u64::MAX)?;
    let byte = |i: usize| number(i, 127).map(|v| v as u8);
    let event = match (f.get(1).copied(), f.len()) {
        (Some("on"), 4) => MidiEvent::NoteOn {
            channel: 0,
            note: byte(2)?,
            velocity: byte(3)?,
        },
        (Some("off"), 3) => MidiEvent::NoteOff {
            channel: 0,
            note: byte(2)?,
            velocity: 0,
        },
        (Some("cc"), 4) => MidiEvent::ControlChange {
            channel: 0,
            controller: byte(2)?,
            value: byte(3)?,
        },
        (Some("bend"), 3) => MidiEvent::PitchBend {
            channel: 0,
            value: number(2, 16_383)? as u16,
        },
        _ => return Err(bad()),
    };
    Ok(TimedEvent {
        frame: frame_of_tick(tick),
        event,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_parse_on_the_tick_axis() {
        let e = parse_event("2000:on:60:100").unwrap();
        assert_eq!(e.frame, frame_of_tick(2000));
        assert_eq!(
            e.event,
            MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100
            }
        );
        assert_eq!(
            parse_event("1:cc:7:64").unwrap().event,
            MidiEvent::ControlChange {
                channel: 0,
                controller: 7,
                value: 64
            }
        );
        assert_eq!(
            parse_event("1:bend:16383").unwrap().event,
            MidiEvent::PitchBend {
                channel: 0,
                value: 16_383
            }
        );
        for bad in ["1:on:60", "1:cc:7:200", "1:bend:16384", "x:off:60", "1:x"] {
            assert!(parse_event(bad).is_err(), "{bad}");
        }
    }
}
