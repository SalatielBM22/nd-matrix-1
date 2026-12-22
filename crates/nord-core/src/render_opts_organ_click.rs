//! The organ switches of the shared firmware options: `--organ-key-click on|off`,
//! `--b3-key-weights on|off` (the firmware key taper,
//! `organ/b3_key_taper.rs`), `--b3-percussion-weights on|off` (`organ/b3_perc_weights.rs`),
//! `--b3-wheel-law on|off` (the firmware leakage and Click Level curve, `organ/b3_wheel_law.rs`)
//! `--vox-vibrato-program on|off` (`engine/vox_vibrato.rs`) and `--vox-key-queue on|off`
//! (`organ/vox_queue.rs`).
//!
//! The native organ adds a bandpass noise burst on note-on / note-off (`organ/keyclick.rs`,
//! ASSUMED, TD-04) that the firmware organ lane does not produce (the LLE lane has no energy
//! above 2 kHz, `docs/research/organ-hf-gap.md`). `None` leaves the engine default (on);
//! `Some(false)` switches it off on both organ layers. Plain field writes, safe between blocks.

use crate::engine::Stage4Engine;

impl Stage4Engine {
    /// Installs the organ tables that are on by default with a readable OS update file (the wheel
    /// law, D1152, and the key taper, D1158). A real-time host calls this while it builds the
    /// engine: the first firmware options then find the tables loaded, so the audio thread reads
    /// no file and takes no cache lock. Setup-time call. Does nothing without the file.
    pub fn preload_default_organ_tables(&mut self) {
        if matches!(crate::organ::b3_wheel_law_status(), Ok(true)) {
            apply_b3_wheel_law(self, Some(true));
        }
        if matches!(crate::organ::b3_key_weights_status(), Ok(true)) {
            apply_b3_key_weights(self, Some(true));
        }
    }
}

/// Applies `--organ-key-click` to both organ layers (`None` leaves the engine untouched).
pub fn apply_organ_key_click(engine: &mut Stage4Engine, on: Option<bool>) {
    if let Some(on) = on {
        engine.organ_a.key_click_enabled = on;
        engine.organ_b.key_click_enabled = on;
    }
}

/// The `--b3-wheel-law` value when no flag is given (D1152): on when `NS4_WAVE_TABLES` (`env`)
/// names an OS update file the law can be read from, unset otherwise. `--legacy-all` keeps the
/// native weights. `loadable` reads the file, so it is asked only when the variable is set.
pub(crate) fn default_b3_wheel_law(
    legacy_all: bool,
    env: Option<&str>,
    loadable: impl FnOnce() -> bool,
) -> Option<bool> {
    let named = env.is_some_and(|v| !v.trim().is_empty());
    (!legacy_all && named && loadable()).then_some(true)
}

/// Applies `--b3-wheel-law` to both organ layers (`None` leaves the engine untouched). A layer
/// already in the asked state is left alone: the standalone applies its options again on the audio
/// thread, and the setter reads the environment and locks the table cache.
pub fn apply_b3_wheel_law(engine: &mut Stage4Engine, on: Option<bool>) {
    let Some(on) = on else { return };
    for organ in [&mut engine.organ_a, &mut engine.organ_b] {
        if on != organ.b3_wheel_law_loaded() {
            organ.set_b3_wheel_law(on);
        }
    }
}

/// Applies `--b3-key-weights` to both organ layers (`None` leaves the engine untouched). A layer
/// already in the asked state is left alone: the standalone applies its options again on the audio
/// thread, and the setter reads the environment and locks the table cache.
pub fn apply_b3_key_weights(engine: &mut Stage4Engine, on: Option<bool>) {
    let Some(on) = on else { return };
    for organ in [&mut engine.organ_a, &mut engine.organ_b] {
        if on != organ.b3_key_weights_loaded() {
            organ.set_b3_key_weights(on);
        }
    }
}

/// The `--b3-key-weights` value when no flag is given (D1158): on when `NS4_WAVE_TABLES` (`env`)
/// names an OS update file the taper can be read from, unset otherwise. `--legacy-all` keeps the
/// captured weights. `loadable` reads the file, so it is asked only when the variable is set.
pub(crate) fn default_b3_key_weights(
    legacy_all: bool,
    env: Option<&str>,
    loadable: impl FnOnce() -> bool,
) -> Option<bool> {
    let named = env.is_some_and(|v| !v.trim().is_empty());
    (!legacy_all && named && loadable()).then_some(true)
}

/// Applies `--b3-percussion-weights` to both organ layers, like [`apply_b3_wheel_law`].
pub fn apply_b3_percussion_weights(engine: &mut Stage4Engine, on: Option<bool>) {
    let Some(on) = on else { return };
    for organ in [&mut engine.organ_a, &mut engine.organ_b] {
        if on || organ.b3_percussion_weights_loaded() {
            organ.set_b3_percussion_weights(on);
        }
    }
}

/// Applies `--vox-vibrato-program` (`None` leaves the engine untouched).
pub fn apply_vox_vibrato(engine: &mut Stage4Engine, on: Option<bool>) {
    if let Some(on) = on {
        engine.set_vox_vibrato_from_program(on);
    }
}

/// Applies `--vox-key-queue` to both organ layers (`None` leaves the engine untouched).
pub fn apply_vox_key_queue(engine: &mut Stage4Engine, on: Option<bool>) {
    if let Some(on) = on {
        engine.organ_a.set_vox_key_queue(on);
        engine.organ_b.set_vox_key_queue(on);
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
    fn the_wheel_law_defaults_on_only_with_a_readable_update_file() {
        assert_eq!(
            default_b3_wheel_law(false, Some("os.zip"), || true),
            Some(true)
        );
        assert_eq!(default_b3_wheel_law(false, Some("os.zip"), || false), None);
        assert_eq!(default_b3_wheel_law(true, Some("os.zip"), || true), None);
        for env in [None, Some(""), Some("  ")] {
            assert_eq!(
                default_b3_wheel_law(false, env, || panic!("not asked")),
                None
            );
        }
        // an explicit flag beats the default
        let off = FirmwareOptions::from_args_with_env(&args(&["--b3-wheel-law", "off"]), None);
        assert_eq!(off.unwrap().b3_wheel_law, Some(false));
    }

    #[test]
    fn a_readable_update_file_turns_the_wheel_law_on_by_default() {
        // Needs the OS update file, like the other file-gated tests here.
        let Ok(path) = std::env::var("NS4_WAVE_TABLES") else {
            return;
        };
        let parse = |a: &[&str]| FirmwareOptions::from_args_with_env(&args(a), Some(&path));
        assert_eq!(parse(&[]).unwrap().b3_wheel_law, Some(true));
        let off = parse(&["--b3-wheel-law", "off"]).unwrap();
        assert_eq!(off.b3_wheel_law, Some(false));
    }

    #[test]
    fn the_wheel_law_is_unset_without_an_update_file_and_parses() {
        assert_eq!(FirmwareOptions::default().b3_wheel_law, None);
        let o = FirmwareOptions::from_args(&args(&["--b3-wheel-law", "off"])).unwrap();
        assert_eq!(o.b3_wheel_law, Some(false));
        assert!(o.summary().contains("b3-wheel-law=off"));
        assert!(FirmwareOptions::from_args(&args(&["--b3-wheel-law", "x"])).is_err());
        // without an OS update file "on" must fail instead of reporting a law it cannot apply
        if std::env::var_os("NS4_WAVE_TABLES").is_none() {
            assert!(FirmwareOptions::from_args(&args(&["--b3-wheel-law", "on"])).is_err());
        }
        let mut e = Stage4Engine::new(48_000.0);
        apply_b3_wheel_law(&mut e, Some(false));
        assert!(!e.organ_a.b3_wheel_law_loaded() && !e.organ_b.b3_wheel_law_loaded());
    }

    #[test]
    fn the_vox_vibrato_switch_is_off_by_default_and_parses() {
        assert_eq!(FirmwareOptions::default().vox_vibrato_program, None);
        let o = FirmwareOptions::from_args(&args(&["--vox-vibrato-program", "on"])).unwrap();
        assert_eq!(o.vox_vibrato_program, Some(true));
        assert!(o.summary().contains("vox-vibrato-program=on"));
        assert!(FirmwareOptions::from_args(&args(&["--vox-vibrato-program", "x"])).is_err());
    }

    #[test]
    fn the_vox_key_queue_switch_is_off_by_default_and_reaches_both_layers() {
        assert_eq!(FirmwareOptions::default().vox_key_queue, None);
        let o = FirmwareOptions::from_args(&args(&["--vox-key-queue", "on"])).unwrap();
        assert_eq!(o.vox_key_queue, Some(true));
        assert!(o.summary().contains("vox-key-queue=on"));
        let mut e = Stage4Engine::new(48_000.0);
        assert!(!e.organ_a.vox_key_queue() && !e.organ_b.vox_key_queue());
        o.apply_to(&mut e);
        assert!(e.organ_a.vox_key_queue() && e.organ_b.vox_key_queue());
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

    #[test]
    fn the_key_taper_defaults_on_only_with_a_readable_update_file() {
        assert_eq!(
            default_b3_key_weights(false, Some("os.zip"), || true),
            Some(true)
        );
        assert_eq!(
            default_b3_key_weights(false, Some("os.zip"), || false),
            None
        );
        assert_eq!(default_b3_key_weights(true, Some("os.zip"), || true), None);
        for env in [None, Some(""), Some("  ")] {
            assert_eq!(
                default_b3_key_weights(false, env, || panic!("not asked")),
                None
            );
        }
        // an explicit flag beats the default
        let off = FirmwareOptions::from_args_with_env(&args(&["--b3-key-weights", "off"]), None);
        assert_eq!(off.unwrap().b3_key_weights, Some(false));
    }

    #[test]
    fn a_readable_update_file_turns_the_key_taper_on_by_default() {
        // Needs the OS update file, like the other file-gated tests here.
        let Ok(path) = std::env::var("NS4_WAVE_TABLES") else {
            return;
        };
        let parse = |a: &[&str]| FirmwareOptions::from_args_with_env(&args(a), Some(&path));
        let on = parse(&[]).unwrap();
        assert_eq!(on.b3_key_weights, Some(true));
        assert_eq!(parse(&["--legacy-all"]).unwrap().b3_key_weights, None);
        let mut e = Stage4Engine::new(48_000.0);
        on.apply_to(&mut e);
        assert!(e.organ_a.b3_key_weights_loaded() && e.organ_b.b3_key_weights_loaded());
    }

    #[test]
    fn preloading_installs_the_default_tables_exactly_when_the_file_is_readable() {
        let mut e = Stage4Engine::new(48_000.0);
        e.preload_default_organ_tables();
        let taper = matches!(crate::organ::b3_key_weights_status(), Ok(true));
        let law = matches!(crate::organ::b3_wheel_law_status(), Ok(true));
        for organ in [&e.organ_a, &e.organ_b] {
            assert_eq!(organ.b3_key_weights_loaded(), taper);
            assert_eq!(organ.b3_wheel_law_loaded(), law);
        }
        // an opt-out that arrives afterwards still wins
        apply_b3_key_weights(&mut e, Some(false));
        assert!(!e.organ_a.b3_key_weights_loaded() && !e.organ_b.b3_key_weights_loaded());
    }

    #[test]
    fn the_b3_key_weights_switch_is_unset_without_an_update_file() {
        assert_eq!(FirmwareOptions::default().b3_key_weights, None);
        let o = FirmwareOptions::from_args(&args(&["--b3-key-weights", "off"])).unwrap();
        assert_eq!(o.b3_key_weights, Some(false));
        assert!(o.summary().contains("b3-key-weights=off"));
        assert!(FirmwareOptions::from_args(&args(&["--b3-key-weights", "x"])).is_err());
        let mut e = Stage4Engine::new(48_000.0);
        apply_b3_key_weights(&mut e, Some(false));
        assert!(!e.organ_a.b3_key_weights_loaded() && !e.organ_b.b3_key_weights_loaded());
    }

    /// Runs only with an OS update file (`NS4_WAVE_TABLES`, local, never committed).
    #[test]
    fn on_changes_the_percussion_render_and_off_restores_it() {
        if std::env::var_os("NS4_WAVE_TABLES").is_none() {
            return;
        }
        let on = FirmwareOptions::from_args(&args(&["--b3-percussion-weights", "on"])).unwrap();
        let render = |weights: Option<bool>| {
            let mut e = Stage4Engine::new(48_000.0);
            e.organ_a.tonewheel_source = crate::organ::ToneWheelSource::B3Wheels;
            e.organ_a.percussion_enabled = true;
            apply_b3_percussion_weights(&mut e, weights);
            e.handle_midi(crate::midi::MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let (mut l, mut r) = (vec![0.0f32; 4800], vec![0.0f32; 4800]);
            e.process_block(&mut l, &mut r);
            l
        };
        let plain = render(None);
        assert_ne!(render(on.b3_percussion_weights), plain);
        assert_eq!(render(Some(false)), plain);
    }

    #[test]
    fn the_b3_percussion_weights_switch_is_off_by_default_and_parses() {
        assert_eq!(FirmwareOptions::default().b3_percussion_weights, None);
        let args_off = args(&["--b3-percussion-weights", "off"]);
        let o = FirmwareOptions::from_args(&args_off).unwrap();
        assert_eq!(o.b3_percussion_weights, Some(false));
        assert!(o.summary().contains("b3-percussion-weights=off"));
        assert!(FirmwareOptions::from_args(&args(&["--b3-percussion-weights", "x"])).is_err());
        if std::env::var_os("NS4_WAVE_TABLES").is_none() {
            let on = args(&["--b3-percussion-weights", "on"]);
            assert!(FirmwareOptions::from_args(&on).is_err());
        }
        let mut e = Stage4Engine::new(48_000.0);
        apply_b3_percussion_weights(&mut e, Some(false));
        assert!(!e.organ_a.b3_percussion_weights_loaded());
        assert!(!e.organ_b.b3_percussion_weights_loaded());
    }
}
