//! Nord Stage 4 MIDI CC Implementation & Event Parser.
//!
//! Spec: `docs/specs/midi-and-control.md`

/// MIDI CC numbers of the Nord Stage 4 control surface.
///
/// Provenance, per item (spec `docs/specs/midi-and-control.md` section 3). Source: Nord Stage 4
/// User Manual v1.6X Appendix II, p.68-70 (the PDF is local-only, `.reference/`); the check is the
/// unit test `appendix_ii_numbers_are_distinct_and_match_the_manual` below, which pins the numbers.
/// - `VERIFIED` (manual p.68-70, number and name): `SYNTH_FILTER_CUTOFF` 59, `SYNTH_FILTER_RESONANCE`
///   60, `ROTARY_SPEED` 108, `MOD1_AMOUNT` 85, `LAYER_SCENE` 8, `ORGAN_FOCUS_SCENE_1` 82,
///   `SYNTH_FOCUS_SCENE_1` 115, `MASTER_COMPRESSOR` 117 (Compressor Amount, p.69), the drawbars
///   16..24. The Dev group and Bank Select numbers follow p.57 and p.62.
/// - Layer levels are plain CCs, not NRPN: Organ A 13 / B 14, Piano A 34 / B 63, Synth A 43 /
///   B 37 / C 39 (`VERIFIED` p.68-70, constants below; not yet wired into the dispatcher). Only
///   the Organ and Piano models are NRPN (2:16, 2:32-34).
/// - Legacy numbers of older code (Synth attack / release 71 / 72, Piano timbre 42, string
///   resonance / pedal noise 44 / 45, Synth osc mode / shape 50 / 51, Organ vibrato / percussion
///   26..31, Reverb wet 91, Delay mix 94) contradict the manual and were removed.
pub mod cc {
    pub const BANK_SELECT_MSB: u8 = 0;
    pub const MOD_WHEEL: u8 = 1;
    pub const ORGAN_SWELL: u8 = 4;
    /// Volume pedal (Dev group, manual p.62).
    pub const VOLUME: u8 = 7;
    /// Layer Scene: `0..63` Scene I, `64..127` Scene II.
    pub const LAYER_SCENE: u8 = 8;
    pub const CONTROL_PEDAL: u8 = 11;
    pub const ORGAN_LAYER_A_LEVEL: u8 = 13;
    pub const ORGAN_LAYER_B_LEVEL: u8 = 14;
    pub const DRAWBAR_1_16: u8 = 16;
    pub const DRAWBAR_9_1: u8 = 24;
    pub const BANK_SELECT_LSB: u8 = 32;
    pub const PIANO_LAYER_A_LEVEL: u8 = 34;
    pub const SYNTH_LAYER_B_LEVEL: u8 = 37;
    pub const SYNTH_LAYER_C_LEVEL: u8 = 39;
    pub const SYNTH_LAYER_A_LEVEL: u8 = 43;
    pub const SYNTH_FILTER_CUTOFF: u8 = 59;
    pub const SYNTH_FILTER_RESONANCE: u8 = 60;
    pub const SUSTAIN_PEDAL: u8 = 64;
    pub const SOSTENUTO_PEDAL: u8 = 66;
    pub const PIANO_LAYER_B_LEVEL: u8 = 63;
    pub const SOFT_PEDAL: u8 = 67;
    /// Organ Layers Focus Scene I (no engine focus state yet: received and ignored).
    pub const ORGAN_FOCUS_SCENE_1: u8 = 82;
    pub const MOD1_AMOUNT: u8 = 85;
    pub const ROTARY_SPEED: u8 = 108;
    /// Synth Layers Focus Scene I (no engine focus state yet: received and ignored).
    pub const SYNTH_FOCUS_SCENE_1: u8 = 115;
    pub const MASTER_COMPRESSOR: u8 = 117;
    pub const ALL_SOUND_OFF: u8 = 120;
    pub const ALL_NOTES_OFF: u8 = 123;
}

/// Decoded real-time MIDI event for the `Stage4Engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    ChannelAftertouch {
        channel: u8,
        pressure: u8,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    /// 14-bit pitch bend, `0..=16383`, centre `8192`.
    PitchBend {
        channel: u8,
        value: u16,
    },
}

impl MidiEvent {
    /// Parses a 2- or 3-byte standard MIDI channel message.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let status = *bytes.first()?;
        if !(0x80..0xF0).contains(&status) {
            return None;
        }
        let kind = status & 0xF0;
        let channel = status & 0x0F;
        match kind {
            0x80 if bytes.len() >= 3 => Some(Self::NoteOff {
                channel,
                note: bytes[1] & 0x7F,
                velocity: bytes[2] & 0x7F,
            }),
            0x90 if bytes.len() >= 3 => {
                let note = bytes[1] & 0x7F;
                let velocity = bytes[2] & 0x7F;
                if velocity == 0 {
                    Some(Self::NoteOff {
                        channel,
                        note,
                        velocity: 0,
                    })
                } else {
                    Some(Self::NoteOn {
                        channel,
                        note,
                        velocity,
                    })
                }
            }
            0xB0 if bytes.len() >= 3 => Some(Self::ControlChange {
                channel,
                controller: bytes[1] & 0x7F,
                value: bytes[2] & 0x7F,
            }),
            0xC0 if bytes.len() >= 2 => Some(Self::ProgramChange {
                channel,
                program: bytes[1] & 0x7F,
            }),
            0xD0 if bytes.len() >= 2 => Some(Self::ChannelAftertouch {
                channel,
                pressure: bytes[1] & 0x7F,
            }),
            0xE0 if bytes.len() >= 3 => Some(Self::PitchBend {
                channel,
                value: (u16::from(bytes[2] & 0x7F) << 7) | u16::from(bytes[1] & 0x7F),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_midi_messages_and_velocity_zero_note_off() {
        assert_eq!(
            MidiEvent::from_bytes(&[0x90, 60, 100]),
            Some(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100
            })
        );
        assert_eq!(
            MidiEvent::from_bytes(&[0x90, 60, 0]),
            Some(MidiEvent::NoteOff {
                channel: 0,
                note: 60,
                velocity: 0
            })
        );
        assert_eq!(
            MidiEvent::from_bytes(&[0xB0, cc::MOD_WHEEL, 64]),
            Some(MidiEvent::ControlChange {
                channel: 0,
                controller: 1,
                value: 64
            })
        );
        assert_eq!(
            MidiEvent::from_bytes(&[0xD2, 99]),
            Some(MidiEvent::ChannelAftertouch {
                channel: 2,
                pressure: 99
            })
        );
        // LSB 0x01, MSB 0x40 -> 8193 (one step above centre).
        assert_eq!(
            MidiEvent::from_bytes(&[0xE3, 0x01, 0x40]),
            Some(MidiEvent::PitchBend {
                channel: 3,
                value: 8193
            })
        );
    }

    /// Appendix II numbers (manual p.68-70) and the Dev group CCs must not collide.
    #[test]
    fn appendix_ii_numbers_are_distinct_and_match_the_manual() {
        assert_eq!(
            (cc::SYNTH_FILTER_CUTOFF, cc::SYNTH_FILTER_RESONANCE),
            (59, 60)
        );
        assert_eq!(
            (cc::ROTARY_SPEED, cc::MOD1_AMOUNT, cc::LAYER_SCENE),
            (108, 85, 8)
        );
        assert_eq!(
            (cc::ORGAN_FOCUS_SCENE_1, cc::SYNTH_FOCUS_SCENE_1),
            (82, 115)
        );
        assert_eq!((cc::VOLUME, cc::MASTER_COMPRESSOR), (7, 117));
        // Layer levels are plain CCs (p.68-70), not NRPN.
        assert_eq!((cc::ORGAN_LAYER_A_LEVEL, cc::ORGAN_LAYER_B_LEVEL), (13, 14));
        assert_eq!((cc::PIANO_LAYER_A_LEVEL, cc::PIANO_LAYER_B_LEVEL), (34, 63));
        assert_eq!(
            (
                cc::SYNTH_LAYER_A_LEVEL,
                cc::SYNTH_LAYER_B_LEVEL,
                cc::SYNTH_LAYER_C_LEVEL
            ),
            (43, 37, 39)
        );
        let all = [
            cc::ORGAN_LAYER_A_LEVEL,
            cc::ORGAN_LAYER_B_LEVEL,
            cc::PIANO_LAYER_A_LEVEL,
            cc::PIANO_LAYER_B_LEVEL,
            cc::SYNTH_LAYER_A_LEVEL,
            cc::SYNTH_LAYER_B_LEVEL,
            cc::SYNTH_LAYER_C_LEVEL,
            cc::BANK_SELECT_MSB,
            cc::MOD_WHEEL,
            cc::ORGAN_SWELL,
            cc::VOLUME,
            cc::LAYER_SCENE,
            cc::CONTROL_PEDAL,
            cc::BANK_SELECT_LSB,
            cc::SYNTH_FILTER_CUTOFF,
            cc::SYNTH_FILTER_RESONANCE,
            cc::SUSTAIN_PEDAL,
            cc::SOSTENUTO_PEDAL,
            cc::SOFT_PEDAL,
            cc::ORGAN_FOCUS_SCENE_1,
            cc::MOD1_AMOUNT,
            cc::ROTARY_SPEED,
            cc::SYNTH_FOCUS_SCENE_1,
            cc::MASTER_COMPRESSOR,
            cc::ALL_SOUND_OFF,
            cc::ALL_NOTES_OFF,
        ];
        let mut sorted = all.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len());
    }
}
