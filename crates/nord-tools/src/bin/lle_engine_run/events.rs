//! Parsers of the timed events of `lle_engine_run`.

use nord_arm::machine::system::Message;
use nord_core::lle_io::LleEvent;

/// `TICK:NOTE:VEL` of `--note-on`, `TICK:NOTE` of `--note-off`, `TICK:CC:VALUE` of `--cc`,
/// `TICK:PROGRAM` of `--pc`.
pub(super) fn parse_event(kind: &str, v: &str) -> Result<(u64, LleEvent), String> {
    let f: Vec<u64> = v
        .split(':')
        .map(|x| x.parse::<u64>().map_err(|e| format!("{kind} {v:?}: {e}")))
        .collect::<Result<_, _>>()?;
    let bad = || format!("bad {kind} {v:?} (data bytes are 0..=127)");
    if f.iter().skip(1).any(|x| *x > 127) {
        return Err(bad());
    }
    match (kind, f.as_slice()) {
        ("--note-on", [t, n, vel]) => Ok((
            *t,
            LleEvent::NoteOn {
                channel: 0,
                note: u8::try_from(*n).map_err(|_| bad())?,
                velocity: u8::try_from(*vel).map_err(|_| bad())?,
            },
        )),
        ("--note-off", [t, n]) => Ok((
            *t,
            LleEvent::NoteOff {
                channel: 0,
                note: u8::try_from(*n).map_err(|_| bad())?,
                velocity: 0,
            },
        )),
        ("--cc", [t, c, v]) => Ok((
            *t,
            LleEvent::ControlChange {
                channel: 0,
                controller: u8::try_from(*c).map_err(|_| bad())?,
                value: u8::try_from(*v).map_err(|_| bad())?,
            },
        )),
        ("--pc", [t, p]) => Ok((
            *t,
            LleEvent::ProgramChange {
                channel: 0,
                program: u8::try_from(*p).map_err(|_| bad())?,
            },
        )),
        _ => Err(bad()),
    }
}

/// `TICK:VALUE` of `--bend` (14 bit pitch bend, centre 8192).
pub(super) fn parse_bend(v: &str) -> Result<(u64, LleEvent), String> {
    let bad = || format!("bad --bend {v:?} (want TICK:VALUE, value 0..=16383)");
    let (tick, value) = v.split_once(':').ok_or_else(bad)?;
    let tick = tick.parse::<u64>().map_err(|_| bad())?;
    match value.parse::<u16>() {
        Ok(value) if value <= 16_383 => Ok((tick, LleEvent::PitchBend { channel: 0, value })),
        _ => Err(bad()),
    }
}

/// `TICK:PATH:COMM:WORD:VALUE` of `--dsp-message`.
pub(super) fn parse_dsp_message(v: &str) -> Result<(u64, Message), String> {
    let f: Vec<&str> = v.split(':').collect();
    let bad = || format!("bad --dsp-message {v:?} (want TICK:PATH:COMM:WORD:VALUE)");
    if f.len() != 5 {
        return Err(bad());
    }
    let number = |s: &str| -> Result<u32, String> {
        if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).map_err(|_| bad())
        } else {
            s.parse().map_err(|_| bad())
        }
    };
    let tick = f[0].parse::<u64>().map_err(|_| bad())?;
    let path = u8::try_from(number(f[1])?).map_err(|_| bad())?;
    let comm = u8::try_from(number(f[2])?).map_err(|_| bad())?;
    let word1 = number(f[3])?;
    let word2 = number(f[4])?;
    Ok((
        tick,
        Message {
            path,
            comm,
            word1,
            word2,
            pc: 0,
            age: 0,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_bytes_above_127_are_rejected() {
        assert!(parse_event("--note-on", "1:60:127").is_ok());
        assert!(parse_event("--note-on", "1:60:128").is_err());
        assert!(parse_event("--note-off", "1:200").is_err());
    }

    #[test]
    fn a_controller_event_carries_its_values_and_rejects_big_ones() {
        assert!(matches!(
            parse_event("--cc", "5:64:127").unwrap(),
            (
                5,
                LleEvent::ControlChange {
                    channel: 0,
                    controller: 64,
                    value: 127
                }
            )
        ));
        assert!(parse_event("--cc", "5:64:128").is_err());
    }

    #[test]
    fn a_program_change_is_parsed_as_an_event() {
        assert!(matches!(
            parse_event("--pc", "6000:0").unwrap(),
            (
                6000,
                LleEvent::ProgramChange {
                    channel: 0,
                    program: 0
                }
            )
        ));
        assert!(parse_event("--pc", "6000:128").is_err());
        assert!(parse_event("--pc", "6000").is_err());
    }

    #[test]
    fn a_note_event_carries_its_tick_and_channel_zero() {
        let (t, e) = parse_event("--note-off", "9:61").unwrap();
        assert_eq!(t, 9);
        assert!(matches!(
            e,
            LleEvent::NoteOff {
                channel: 0,
                note: 61,
                velocity: 0
            }
        ));
    }

    #[test]
    fn dsp_message_parses_decimal_ticks_and_hex_words() {
        assert_eq!(
            parse_dsp_message("1000:1:4:0x9403e:0x3f800000").unwrap(),
            (
                1000,
                Message {
                    path: 1,
                    comm: 4,
                    word1: 0x9403e,
                    word2: 0x3f80_0000,
                    pc: 0,
                    age: 0,
                }
            )
        );
        assert!(parse_dsp_message("x:1:4:0:0").is_err());
    }

    #[test]
    fn a_pitch_bend_is_14_bit() {
        assert_eq!(
            parse_bend("7:16383"),
            Ok((
                7,
                LleEvent::PitchBend {
                    channel: 0,
                    value: 16_383
                }
            ))
        );
        for bad in ["7", "7:16384", "x:0", "7:-1"] {
            assert!(parse_bend(bad).is_err(), "{bad}");
        }
    }
}
