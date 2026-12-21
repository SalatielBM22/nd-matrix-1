//! The key-click switch of the shared firmware options (`--organ-key-click on|off`).
//!
//! The native organ adds a bandpass noise burst on note-on / note-off (`organ/keyclick.rs`,
//! ASSUMED, TD-04) that the firmware organ lane does not produce (the LLE lane has no energy
//! above 2 kHz, `docs/research/organ-hf-gap.md`). `None` leaves the engine default (on);
//! `Some(false)` switches it off on both organ layers. Plain field writes, safe between blocks.

use crate::engine::Stage4Engine;

/// Applies `--organ-key-click` to both organ layers (`None` leaves the engine untouched).
pub fn apply_organ_key_click(engine: &mut Stage4Engine, on: Option<bool>) {
    if let Some(on) = on {
        engine.organ_a.key_click_enabled = on;
        engine.organ_b.key_click_enabled = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn none_keeps_the_default_and_off_reaches_both_layers() {
        let mut e = Stage4Engine::new(48_000.0);
        apply_organ_key_click(&mut e, None);
        assert!(e.organ_a.key_click_enabled && e.organ_b.key_click_enabled);
        apply_organ_key_click(&mut e, Some(false));
        assert!(!e.organ_a.key_click_enabled && !e.organ_b.key_click_enabled);
        apply_organ_key_click(&mut e, Some(true));
        assert!(e.organ_a.key_click_enabled && e.organ_b.key_click_enabled);
    }

    #[test]
    fn the_flag_parses_and_is_unset_by_default() {
        assert_eq!(FirmwareOptions::default().organ_key_click, None);
        let o = FirmwareOptions::from_args(&args(&["--organ-key-click", "off"])).unwrap();
        assert_eq!(o.organ_key_click, Some(false));
        assert!(o.summary().contains("organ-key-click=off"));
        assert!(FirmwareOptions::from_args(&args(&["--organ-key-click", "x"])).is_err());
    }

    #[test]
    fn off_changes_the_note_on_transient_of_a_b3_render() {
        let render = |click: Option<bool>| {
            let mut e = Stage4Engine::new(48_000.0);
            apply_organ_key_click(&mut e, click);
            e.handle_midi(crate::midi::MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let (mut l, mut r) = (vec![0.0f32; 480], vec![0.0f32; 480]);
            e.process_block(&mut l, &mut r);
            l
        };
        assert_ne!(render(None), render(Some(false)));
    }

    #[test]
    fn apply_exact_turns_the_click_off_and_restores_it() {
        let mut e = Stage4Engine::new(48_000.0);
        let off = FirmwareOptions {
            organ_key_click: Some(false),
            ..FirmwareOptions::default()
        };
        off.apply_exact(&mut e);
        assert!(!e.organ_a.key_click_enabled && !e.organ_b.key_click_enabled);
        FirmwareOptions::default().apply_exact(&mut e);
        assert!(e.organ_a.key_click_enabled && e.organ_b.key_click_enabled);
    }
}
