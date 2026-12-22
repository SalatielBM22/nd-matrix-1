//! `Stage4Engine` MIDI dispatch: note routing across layers, splits, channels and controllers.

use super::*;

/// MIDI data bytes are 7 bit. A host can still hand over a wildcard key (CLAP `-1`, seen as 255)
/// or a corrupt controller number; indexing the per-note tables with one would panic on the audio
/// thread (found by `clap-validator` `process-note-wildcard`), so such events are dropped.
fn data_bytes_in_range(event: MidiEvent) -> bool {
    match event {
        MidiEvent::NoteOn { note, .. } | MidiEvent::NoteOff { note, .. } => note < 128,
        MidiEvent::ControlChange { controller, .. } => controller < 128,
        MidiEvent::ProgramChange { program, .. } => program < 128,
        MidiEvent::ChannelAftertouch { .. } | MidiEvent::PitchBend { .. } => true,
    }
}

impl Stage4Engine {
    /// Handles a real-time MIDI event across the 4-zone split router, Morph matrix, and 7 layers.
    pub fn handle_midi(&mut self, event: MidiEvent) {
        self.midi_in_count = self.midi_in_count.wrapping_add(1);
        let channel = match event {
            MidiEvent::NoteOn { channel, .. }
            | MidiEvent::NoteOff { channel, .. }
            | MidiEvent::ControlChange { channel, .. }
            | MidiEvent::ChannelAftertouch { channel, .. }
            | MidiEvent::ProgramChange { channel, .. }
            | MidiEvent::PitchBend { channel, .. } => channel,
        };
        if channel >= 16 || !data_bytes_in_range(event) {
            return;
        }
        match event {
            MidiEvent::NoteOn { note, velocity, .. } => {
                let channel_idx = channel as usize;
                let shift = self.incoming_transpose(channel);
                let Some(sounding) = self.transposed_note_by(note, shift) else {
                    return;
                };
                let mut recipients = 0u8;
                for layer in LayerId::ALL {
                    if !self.scene.is_layer_active(layer) {
                        continue;
                    }
                    let Some(route) = self.route_for(layer, channel) else {
                        continue;
                    };
                    let split_gain = if route == NoteRoute::Global {
                        self.keybed_gain(layer, note)
                    } else {
                        1.0
                    };
                    if split_gain <= 0.0 || self.echo_blocks(layer, route) {
                        continue;
                    }
                    let velocity = if route == NoteRoute::Aux {
                        self.aux_kb.curve.map(velocity)
                    } else {
                        velocity
                    };
                    recipients |= 1 << (layer as u8);
                    self.clear_held(layer, sounding);
                    self.layer_note_on(layer, sounding, velocity, split_gain);
                }
                if recipients != 0 {
                    self.held_transpose[channel_idx][note as usize] = shift;
                }
                for layer in LayerId::ALL {
                    if recipients & (1 << (layer as u8)) != 0 {
                        let count =
                            &mut self.note_hold_counts[channel_idx][note as usize][layer as usize];
                        *count = count.saturating_add(1);
                    }
                }
            }
            MidiEvent::NoteOff { note, .. } => {
                let channel_idx = channel as usize;
                for layer in LayerId::ALL {
                    let count =
                        &mut self.note_hold_counts[channel_idx][note as usize][layer as usize];
                    if *count == 0 {
                        continue;
                    }
                    *count -= 1;
                    let held_on_any_channel = self
                        .note_hold_counts
                        .iter()
                        .any(|counts| counts[note as usize][layer as usize] > 0);
                    if !held_on_any_channel {
                        let sounding = self.sounding_note(channel_idx, note);
                        self.release_or_hold(layer, sounding);
                    }
                }
            }
            MidiEvent::ControlChange {
                controller, value, ..
            } => {
                if self.aux_kb.listens_on(channel) && controller == cc::SUSTAIN_PEDAL {
                    self.set_sustain_cc(PedalSource::Aux, value);
                }
                if self.global_midi_channel != Some(channel) {
                    return;
                }
                if !self.accept_global_cc(controller, value) {
                    return;
                }
                let norm = f32::from(value.min(127)) / 127.0;
                match controller {
                    cc::MOD_WHEEL => {
                        self.morph_controllers.mod_wheel = norm;
                        self.extern_forward_device(ExternDevice::ModWheel, value);
                    }
                    cc::CONTROL_PEDAL => {
                        self.set_control_pedal(norm);
                        self.extern_forward_device(ExternDevice::ControlPedal, value);
                    }
                    cc::ORGAN_SWELL => {
                        self.set_swell_pedal(norm);
                        let device = if self.pedals.swell_func == SwellFunc::Volume {
                            ExternDevice::VolumePedal
                        } else {
                            ExternDevice::SwellPedal
                        };
                        self.extern_forward_device(device, value);
                    }
                    cc::DRAWBAR_1_16..=cc::DRAWBAR_9_1 => {
                        let idx = (controller - cc::DRAWBAR_1_16) as usize;
                        let step = ((norm * 8.0).round() as u8).min(8);
                        // the physical bar always moves; the stored preset only follows in Preset mode
                        self.organ_a.live_drawbars[idx] = step;
                        if !self.organ_a.drawbar_live {
                            self.organ_a.drawbars[idx] = step;
                        }
                    }
                    cc::SUSTAIN_PEDAL => self.set_sustain_cc(PedalSource::Global, value),
                    // CC66 / CC67 stand for the TP-2 Middle / Left pedals; the defaults
                    // (Sostenuto / Una Corda) behave exactly as the direct piano calls did.
                    cc::SOSTENUTO_PEDAL => {
                        self.triple_pedal(TripleUnit::Tp2, TriplePedal::Middle, value)
                    }
                    cc::SOFT_PEDAL => self.triple_pedal(TripleUnit::Tp2, TriplePedal::Left, value),
                    cc::VOLUME => {
                        // Volume pedal of the Dev group (manual p.62): scales the master mix
                        // like a swell pedal set to Volume. `ASSUMED` linear by default; the firmware
                        // taper is opt-in (`--firmware-volume-law`, D495).
                        self.pedals.volume = norm;
                        self.extern_forward_device(ExternDevice::VolumePedal, value);
                    }
                    cc::SYNTH_FILTER_CUTOFF => {
                        for m in &mut self.synth_cutoff_morph {
                            m.base = norm;
                        }
                    }
                    cc::SYNTH_FILTER_RESONANCE => {
                        for m in &mut self.synth_morph {
                            m.resonance.base = norm;
                        }
                        self.synth_a.resonance = norm;
                        self.synth_b.resonance = norm;
                        self.synth_c.resonance = norm;
                    }
                    cc::ROTARY_SPEED => {
                        let spd = if value >= 64 {
                            RotarySpeed::Fast
                        } else {
                            RotarySpeed::Slow
                        };
                        self.organ_a.rotary_speed = spd;
                        self.organ_b.rotary_speed = spd;
                    }
                    cc::LAYER_SCENE => {
                        self.scene.scene_2_active = value >= 64;
                    }
                    cc::MOD1_AMOUNT => {
                        // `ASSUMED`: every layer's Mod 1. The manual edits one Mod 1 set per FX-focused layer
                        // (CC31); the engine has no FX focus state to select it by yet.
                        for chain in self.fx_chains.iter_mut() {
                            chain.mod1_amount = norm;
                        }
                    }
                    cc::MASTER_COMPRESSOR => {
                        self.master_bus.compressor_amount = norm;
                    }
                    _ => {}
                }
            }
            MidiEvent::ChannelAftertouch { pressure, .. } => {
                if self.global_midi_channel == Some(channel) && self.midi_menu.dev.receives() {
                    self.morph_controllers.aftertouch = f32::from(pressure.min(127)) / 127.0;
                    self.extern_forward_device(ExternDevice::Aftertouch, pressure.min(127));
                }
            }
            MidiEvent::ProgramChange { program, .. } => {
                if self.global_midi_channel == Some(channel) {
                    self.receive_program_change(program);
                }
            }
            MidiEvent::PitchBend { value, .. } => {
                if self.aux_kb.listens_on(channel) {
                    self.set_pitch_bend(PedalSource::Aux, value);
                }
                if self.global_midi_channel == Some(channel) && self.midi_menu.dev.receives() {
                    self.set_pitch_bend(PedalSource::Global, value);
                }
            }
        }
    }

    pub(super) fn layer_note_on(&mut self, layer: LayerId, note: u8, velocity: u8, gain: f32) {
        if let Some(i) = self.extern_index(layer) {
            // Crossfade gain scales the transmitted velocity; exactly 1.0 outside crossfades.
            let v = (f32::from(velocity) * gain).round().clamp(1.0, 127.0) as u8;
            self.extern_note_on(i, note, v);
            return;
        }
        match layer {
            LayerId::OrganA | LayerId::OrganB if self.defer_organ_note(layer, note, gain) => {}
            LayerId::OrganA => self.organ_a.note_on_with_gain(note, gain),
            LayerId::OrganB => self.organ_b.note_on_with_gain(note, gain),
            LayerId::PianoA => self.piano_a.note_on_with_gain(note, velocity, gain),
            LayerId::PianoB => self.piano_b.note_on_with_gain(note, velocity, gain),
            LayerId::SynthA => self.synth_a.note_on_with_gain(note, velocity, gain),
            LayerId::SynthB => self.synth_b.note_on_with_gain(note, velocity, gain),
            LayerId::SynthC => self.synth_c.note_on_with_gain(note, velocity, gain),
        }
    }

    pub(super) fn layer_note_off(&mut self, layer: LayerId, note: u8) {
        match layer {
            LayerId::OrganA => self.organ_a.note_off(note),
            LayerId::OrganB => self.organ_b.note_off(note),
            LayerId::PianoA => self.piano_a.note_off(note),
            LayerId::PianoB => self.piano_b.note_off(note),
            LayerId::SynthA => self.synth_a.note_off(note),
            LayerId::SynthB => self.synth_b.note_off(note),
            LayerId::SynthC => self.synth_c.note_off(note),
        }
    }

    #[cfg(test)]
    pub(super) fn note_recipients_for_test(&self, channel: u8, note: u8) -> u8 {
        self.note_hold_counts[channel as usize][note as usize]
            .iter()
            .enumerate()
            .fold(0, |mask, (layer, count)| {
                if *count > 0 {
                    mask | (1 << layer)
                } else {
                    mask
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_channel_is_ignored() {
        let mut e = Stage4Engine::new(48_000.0);
        e.handle_midi(MidiEvent::NoteOn {
            channel: 16,
            note: 60,
            velocity: 100,
        });
        assert_eq!(e.note_recipients_for_test(0, 60), 0);
    }

    /// Regression for `clap-validator` `process-note-wildcard`: a wildcard key (255) used to
    /// index past the 128-entry hold table and panic on the audio thread.
    #[test]
    fn out_of_range_data_bytes_are_dropped_without_panicking() {
        let mut e = Stage4Engine::new(48_000.0);
        for note in [128u8, 200, 255] {
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note,
                velocity: 100,
            });
            e.handle_midi(MidiEvent::NoteOff {
                channel: 0,
                note,
                velocity: 0,
            });
        }
        e.handle_midi(MidiEvent::ControlChange {
            channel: 0,
            controller: 255,
            value: 10,
        });
        e.handle_midi(MidiEvent::ProgramChange {
            channel: 0,
            program: 200,
        });
        let mut l = [0.0f32; 64];
        let mut r = [0.0f32; 64];
        e.process_block(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| *s == 0.0), "nothing may sound");
        // A valid note still works afterwards.
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        assert_ne!(e.note_recipients_for_test(0, 60), 0);
    }
}
