//! Re-strike of a note whose earlier voices the damper pedal still holds (default since D282).
//!
//! Evidence: `docs/research/piano-pedal-keyup.md` s3 (`tools/arm_piano_keyup.py`, scenario `d`).
//! On the real firmware, CC64 = 127 then note-on, note-off, note-on of the same key: the second
//! note-on writes the hold word (`F14 = 1.0, F12 = F11 = 0, F16 = 1.0`, the same write the
//! note-off under the pedal makes) to both voice records of the first note and starts a fresh
//! pair on two other records. No fast-damp or release decay reaches the old pair, so it keeps its
//! hold decay until the pedal lifts. The engine damped the previous instance of a re-struck note
//! with its soft release whatever the pedal does; with `firmware_pedal_restrike` it leaves the
//! pedal-held instances ringing.
//!
//! Pedal lift (VERIFIED, `tools/arm_piano_keyup.py --scenario d --skip-spin`): the lift writes the
//! fast-damp record, then the 44 ms release word (`F16 = 0.998954`) to **both** pairs and starts
//! **one** key-up voice (`F15 = 1.0`, `d = 3186`) for the note, not one per instance. The engine
//! plays one key-up sample per note, from the loudest released voice, as that run shows. The 44 ms
//! release against the engine's own release time is the general key-up rule (D226), not this flag.
//!
//! On by default since D282 (owner-approved flip of D263); `--legacy-piano-pedal-restrike` damps.

use super::PianoLayer;

/// One pending key-up at a pedal lift: `(note, velocity, amplitude, gain)`.
pub(super) type KeyUp = (u8, u8, f32, f32);

impl PianoLayer {
    /// `true` when a note-on must leave pedal-held (`sustained`) voices of the same note ringing
    /// instead of damping them (`firmware_pedal_restrike` with the damper pedal down).
    pub(super) fn restrike_keeps_held_voices(&self) -> bool {
        self.firmware_pedal_restrike && self.damper_pedal_down
    }

    /// Soft-releases every earlier, not yet releasing instance of `note` before a new note-on
    /// starts its voices (both the legacy and the firmware voice path call this). With
    /// `restrike_keeps_held_voices` the pedal-held (`sustained`) instances are left ringing.
    pub(super) fn damp_previous_instances(&mut self, note: u8) {
        let keep_held = self.restrike_keeps_held_voices();
        for v in &mut self.voices {
            if v.active
                && !v.is_release_sample
                && v.note == note
                && !v.releasing
                && !(keep_held && v.sustained)
            {
                v.releasing = true;
                v.soft_release = false;
                v.sustained = false;
                v.sostenuto_held = false;
            }
        }
    }
}

/// Adds `entry` to `list[..*count]`. With `one_per_note` an entry of a note already listed
/// replaces it only when it is louder, so a re-struck note gets one key-up sample. Without the
/// flag every voice is appended as before. Returns without writing when the list is full.
pub(super) fn push_key_up(list: &mut [KeyUp], count: &mut usize, entry: KeyUp, one_per_note: bool) {
    if one_per_note {
        if let Some(slot) = list[..*count].iter_mut().find(|e| e.0 == entry.0) {
            if entry.2 > slot.2 {
                *slot = entry;
            }
            return;
        }
    }
    if *count < list.len() {
        list[*count] = entry;
        *count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::npno_level::{test_image, NpnoLevel};
    use super::super::tests::build_test_wav_i16;
    use super::super::{NpnoSound, PianoSampleZone};
    use super::*;
    use std::sync::Arc;

    /// SFZ fixture with a normal and a key-up (`trigger=release`) region on note 60.
    fn key_up_sound() -> Arc<NpnoSound> {
        let sfz = "<group> lokey=c4 hikey=b4 pitch_keycenter=60
<region> sample=n.wav
<region> sample=r.wav trigger=release
";
        let wav = build_test_wav_i16(48_000, 261.63, 16_384);
        Arc::new(NpnoSound::from_sfz_str("Key Up", sfz, |_| Ok(wav.clone())).expect("SFZ parses"))
    }

    fn layer(restrike: bool) -> PianoLayer {
        let mut piano = PianoLayer::new(48_000.0);
        piano.set_sound(Some(key_up_sound()));
        piano.firmware_pedal_restrike = restrike;
        piano
    }

    /// Firmware-level sound (class 5: main + extra voice per note-on) with a key-up zone: the
    /// default `start_firmware_voices` path, which an SFZ fixture never reaches (review of #707).
    fn firmware_layer(restrike: bool) -> PianoLayer {
        let mut image = test_image(60, &[(0, 66, 0), (0, 56, 16), (0, 36, 46)], 40);
        image[0x44] = 5;
        let mut snd = NpnoSound::new_synthetic("fw", 60, &[0.2; 256], 48_000.0);
        let stroke = snd.strokes[0].clone();
        snd.strokes = vec![stroke; 3];
        snd.firmware_level = NpnoLevel::parse(&image).map(Arc::new);
        snd.zones = vec![PianoSampleZone {
            key_low: 0,
            key_high: 127,
            vel_low: 1,
            vel_high: 127,
            root_key: 60,
            tune_cents: 0,
            trigger_release: true,
            damper_down: false,
            stroke_idx: 2,
        }];
        let mut piano = PianoLayer::new(48_000.0);
        piano.set_sound(Some(Arc::new(snd)));
        piano.firmware_velocity_level = true;
        piano.firmware_pedal_restrike = restrike;
        piano
    }

    fn held(piano: &PianoLayer) -> usize {
        piano
            .voices
            .iter()
            .filter(|v| v.active && !v.is_release_sample && v.sustained && !v.releasing)
            .count()
    }

    fn key_ups(piano: &PianoLayer) -> usize {
        piano
            .voices
            .iter()
            .filter(|v| v.active && v.is_release_sample)
            .count()
    }

    /// Pedal down, strike, key up, strike again: the state before the pedal lifts.
    fn restruck(restrike: bool) -> PianoLayer {
        let mut piano = layer(restrike);
        piano.set_damper_pedal(true, 64);
        piano.note_on(60, 90);
        piano.note_off(60);
        piano.note_on(60, 70);
        piano
    }

    #[test]
    fn the_flag_is_on_by_default() {
        // D282: the ARM run shows the hold at the re-strike and the lift releasing both pairs with
        // one key-up start (docs/research/piano-pedal-keyup.md s3, `--scenario d --skip-spin`).
        assert!(PianoLayer::new(48_000.0).firmware_pedal_restrike);
    }

    #[test]
    fn legacy_damps_the_older_instance_of_a_restruck_note() {
        let piano = restruck(false);
        let old: Vec<_> = piano.voices.iter().filter(|v| v.active).collect();
        assert_eq!(old.len(), 2, "old instance plus the new one");
        assert_eq!(old.iter().filter(|v| v.releasing).count(), 1);
        assert_eq!(
            held(&piano),
            0,
            "nothing is pedal-held yet: new voice is key-down"
        );
    }

    #[test]
    fn firmware_keeps_the_pedal_held_instance_ringing() {
        let piano = restruck(true);
        assert_eq!(piano.voices.iter().filter(|v| v.active).count(), 2);
        assert_eq!(
            held(&piano),
            1,
            "the first instance stays held by the pedal"
        );
        assert!(piano
            .voices
            .iter()
            .filter(|v| v.active)
            .all(|v| !v.releasing));
    }

    #[test]
    fn firmware_without_the_pedal_still_damps_a_doubled_note_on() {
        let mut piano = layer(true);
        piano.note_on(60, 90);
        piano.note_on(60, 70);
        assert_eq!(
            piano
                .voices
                .iter()
                .filter(|v| v.active && v.releasing)
                .count(),
            1
        );
    }

    #[test]
    fn firmware_pedal_lift_releases_both_instances_with_one_key_up() {
        let mut piano = restruck(true);
        piano.note_off(60);
        assert_eq!(held(&piano), 2);
        assert_eq!(key_ups(&piano), 0, "no key-up under the pedal");
        piano.set_damper_pedal(false, 64);
        assert_eq!(held(&piano), 0);
        assert!(piano
            .voices
            .iter()
            .filter(|v| v.active && !v.is_release_sample)
            .all(|v| v.releasing));
        assert_eq!(key_ups(&piano), 1, "one key-up per note");
    }

    #[test]
    fn legacy_pedal_lift_spawns_a_key_up_per_released_voice() {
        // Legacy list: the first instance was damped at the re-strike, so one voice is held.
        let mut piano = restruck(false);
        piano.note_off(60);
        piano.set_damper_pedal(false, 64);
        assert!(key_ups(&piano) >= 1);
    }

    fn firmware_restruck(restrike: bool) -> PianoLayer {
        let mut piano = firmware_layer(restrike);
        piano.set_damper_pedal(true, 64);
        piano.note_on(60, 90);
        piano.note_off(60);
        piano.note_on(60, 70);
        piano
    }

    #[test]
    fn firmware_path_legacy_damps_both_voices_of_the_older_instance() {
        let piano = firmware_restruck(false);
        let active: Vec<_> = piano.voices.iter().filter(|v| v.active).collect();
        assert_eq!(active.len(), 4, "two voices per instance");
        assert_eq!(active.iter().filter(|v| v.releasing).count(), 2);
        assert!(active.iter().any(|v| v.releasing && v.extra));
    }

    #[test]
    fn firmware_path_keeps_main_and_extra_voice_of_the_held_instance() {
        let piano = firmware_restruck(true);
        let active: Vec<_> = piano.voices.iter().filter(|v| v.active).collect();
        assert_eq!(active.len(), 4);
        assert!(active.iter().all(|v| !v.releasing), "nothing is damped");
        let held: Vec<_> = active.iter().filter(|v| v.sustained).collect();
        assert_eq!(held.len(), 2, "the first instance stays pedal-held");
        assert!(held.iter().any(|v| v.extra) && held.iter().any(|v| !v.extra));
    }

    #[test]
    fn firmware_path_lift_releases_all_four_voices_with_one_key_up() {
        let mut piano = firmware_restruck(true);
        piano.note_off(60);
        assert_eq!(key_ups(&piano), 0, "no key-up under the pedal");
        piano.set_damper_pedal(false, 64);
        assert!(piano
            .voices
            .iter()
            .filter(|v| v.active && !v.is_release_sample)
            .all(|v| v.releasing));
        assert_eq!(key_ups(&piano), 1);
    }

    #[test]
    fn push_key_up_keeps_the_louder_entry_per_note() {
        let mut list = [(0, 0, 0.0, 0.0); 4];
        let mut n = 0;
        push_key_up(&mut list, &mut n, (60, 90, 0.2, 1.0), true);
        push_key_up(&mut list, &mut n, (60, 70, 0.5, 1.0), true);
        push_key_up(&mut list, &mut n, (60, 50, 0.1, 1.0), true);
        push_key_up(&mut list, &mut n, (62, 80, 0.3, 1.0), true);
        assert_eq!(n, 2);
        assert_eq!(list[0], (60, 70, 0.5, 1.0));
        assert_eq!(list[1], (62, 80, 0.3, 1.0));
    }

    #[test]
    fn push_key_up_without_the_flag_appends_and_stops_when_full() {
        let mut list = [(0, 0, 0.0, 0.0); 2];
        let mut n = 0;
        for amp in [0.1, 0.2, 0.3] {
            push_key_up(&mut list, &mut n, (60, 90, amp, 1.0), false);
        }
        assert_eq!(n, 2, "third entry dropped, list full");
        assert_eq!(list[1].2, 0.2);
    }
}
