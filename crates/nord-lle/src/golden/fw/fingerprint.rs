//! Fingerprinting and `FirmwareWorld` unit tests.

use super::env::{
    fx_amp_from_env, fx_install_from_env, p_default_paced, smp_no_bus_tap_from_env,
    smp_pace_from_env,
};
use super::{FirmwareWorld, PIANO_TICK_BYTES, STAND_IN_TIMES};
use crate::golden::scenario::{Scenario, DEFAULT_VELOCITY};
use crate::golden::world::fingerprint;
use crate::load::SLOTS;
use nord_sharc::runner::sy_rate::legacy_sy_two_isrs;

impl FirmwareWorld {
    /// Like [`crate::golden::world::World::fingerprint`], with `NS4_LLE_SY_LAYERS`,
    /// `boot_ports`, `synth_tap` and `master_clock` passed explicitly so unit tests do not mutate process-global environment
    /// variables.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn fingerprint_with_flags(
        &self,
        sc: &Scenario,
        sy_layers: bool,
        boot_ports: bool,
        synth_tap: bool,
        master_clock: bool,
    ) -> u64 {
        let arm = self.images.arm.as_ref();
        let mut parts: Vec<&[u8]> = vec![];
        if let Some(a) = arm {
            parts.extend([&a.code[..], &a.sram[..]]);
        }
        let (ee_name, ee) = self.eeprom_for(sc).unwrap_or(("", &[]));
        parts.extend([ee_name.as_bytes(), ee]);
        // a pin made with the boot stream is not comparable with one made without it
        parts.push(b"volume127");
        // a run with the library flash is not comparable with one without it
        let flash_tag = crate::library_flash::identity();
        if let Some(t) = &flash_tag {
            parts.push(t.as_bytes());
        }
        if let Some(b) = self.sample_for(sc) {
            // a pin made with a sample bound is not comparable with one made without it
            parts.extend([&b"sample"[..], b]);
            // the stand-ins around the bind change the run as much as the bytes do
            parts.push(&STAND_IN_TIMES);
        }
        if let Some(b) = self.piano_for(sc) {
            // a pin made with a piano bound is not comparable with one made without it
            parts.extend([&b"piano"[..], b, &PIANO_TICK_BYTES]);
            // the tap changes what the chip outputs as much as the bytes do
            if smp_no_bus_tap_from_env() {
                parts.push(b"smp no bus tap");
            } else {
                parts.push(b"smp bus tap 9404E int");
            }
        }
        if sc.velocity != DEFAULT_VELOCITY {
            // a pin made at another velocity is not comparable with the default 100
            parts.push(b"velocity");
            parts.push(std::slice::from_ref(&sc.velocity));
        }
        if p_default_paced() {
            // the live path paces after the boot log (D283): another run than the burst one
            parts.push(b"sy smp pace default d283");
        }
        let pace_bytes = self
            .piano_for(sc)
            .and(smp_pace_from_env())
            .map(|(a, n)| [a.to_le_bytes(), (n as u64).to_le_bytes()].concat());
        if sc.loads("sy") && !legacy_sy_two_isrs() {
            // one SY interrupt per pass and the pitch link (D1213): another run than the legacy one
            parts.push(b"sy one isr per pass");
        }
        if let Some(b) = &pace_bytes {
            // a paced SMP is another run than the burst one
            parts.push(b"smp pace after");
            parts.push(b);
        }
        let panel_env = std::env::var("NS4_LLE_PANEL").ok();
        if let Some(p) = &panel_env {
            // a run with panel turns is another run than one without
            parts.push(b"panel");
            parts.push(p.as_bytes());
        }
        let fx_bytes =
            fx_install_from_env().map(|(a, e)| [a.to_le_bytes(), e.to_le_bytes()].concat());
        if let Some(b) = &fx_bytes {
            // a pin made with the FX stage install is not comparable with one made without it
            parts.push(b"fx install");
            parts.push(b);
        }
        let amp_bytes = fx_amp_from_env().map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat());
        if let Some(b) = &amp_bytes {
            parts.push(b"fx amp");
            parts.push(b);
        }
        let edit_env = std::env::var("NS4_LLE_FX_EDIT").ok();
        if let Some(e) = &edit_env {
            // a run with effect edits is another run than one without
            parts.push(b"fx edit");
            parts.push(e.as_bytes());
        }
        if sy_layers {
            // a pin made with SY layer B/C routing is not comparable with one made without it
            parts.push(b"sy layers");
        }
        if boot_ports {
            // a pin made with live boot-recall port capture differs from a boot-log replay pin
            parts.push(b"boot_ports");
        }
        if synth_tap {
            // a pin made with the synth voice tap (unity-gain stand-in) is another run
            parts.push(b"synth_tap");
        }
        if master_clock {
            // a fed Master Clock position lets an arpeggiator step: another run
            parts.push(b"master_clock");
        }
        let tempo = self.tempo_bpm.map(f64::to_le_bytes);
        if let Some(t) = &tempo {
            // another Master Clock rate steps an arpeggiator differently: another run
            parts.extend([&b"tempo"[..], &t[..]]);
        }
        parts.push(b"boot_log");
        parts.push(self.boot_log.as_deref().unwrap_or(&[]));
        for (i, b) in self.chips(sc) {
            parts.extend([SLOTS[i].5.as_bytes(), &b[..]]);
        }
        fingerprint(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BOOT_LOG_FILE, MASTER_VOLUME};
    use super::*;
    use crate::golden::world::World;
    use crate::load::master_volume_message;
    use std::path::PathBuf;

    /// A directory with placeholder files: `open` reads bytes and parses nothing.
    fn fake_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nord_lle_fw_{tag}_{}", std::process::id()));
        for (sub, file) in [
            ("arm", "bank0_CODE.bin"),
            ("arm", "bank0_SRAM.bin"),
            ("PNO", "core1_sram.bin"),
        ] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join(file), [1u8, 2, 3]).unwrap();
        }
        dir
    }

    #[test]
    fn a_boot_log_in_the_directory_is_read_and_changes_the_fingerprint() {
        use crate::golden::scenario::find;
        let dir = fake_dir("bootlog");
        let sc = find("idle").unwrap();
        let without = FirmwareWorld::open(&dir).unwrap();
        assert!(without.boot_messages().is_empty());
        std::fs::write(
            dir.join(BOOT_LOG_FILE),
            "{\"phase\": \"boot\", \"comm\": 3, \"path\": 1, \"w1\": \"0x92406\", \"w2\": \"0x2a\"}
             {\"phase\": \"settle 1\", \"comm\": 3, \"path\": 1, \"w1\": \"0x1\", \"w2\": \"0x2\"}
",
        )
        .unwrap();
        let with = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let m = with.boot_messages();
        assert_eq!(m.len(), 1, "only the boot phase is replayed");
        assert_eq!((m[0].comm, m[0].word1, m[0].word2), (3, 0x92406, 0x2a));
        assert_ne!(
            without.fingerprint(sc),
            with.fingerprint(sc),
            "a pin made with the boot stream must not match one made without it"
        );
    }

    #[test]
    fn a_tempo_adds_one_message_before_the_volume_and_changes_the_fingerprint() {
        use crate::golden::scenario::find;
        let dir = fake_dir("tempo");
        let mut w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let sc = find("sy-key").unwrap();
        w.tempo_bpm = None;
        let (before, print) = (w.arm_messages(), w.fingerprint(sc));
        w.tempo_bpm = Some(95.0);
        let after = w.arm_messages();
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after[after.len() - 2], crate::golden::tempo::message(95.0));
        assert_ne!(w.fingerprint(sc), print);
    }

    #[test]
    fn the_arm_messages_end_with_the_volume_event_even_without_a_boot_log() {
        let dir = fake_dir("volume");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(w.boot_messages().is_empty());
        let m = w.arm_messages();
        assert_eq!(m.len(), 1, "no boot log: only the volume event");
        let want = master_volume_message(MASTER_VOLUME);
        assert_eq!(
            (m[0].comm, m[0].word1, m[0].word2),
            (want.comm, want.word1, want.word2)
        );
    }

    #[test]
    fn a_scenario_eeprom_replaces_the_default_for_that_scenario_only() {
        use crate::golden::scenario::{find, SAMPLE_EEPROM};
        let dir = fake_dir("eeprom");
        std::fs::write(dir.join("arm").join("eeprom.bin"), [9u8; 4]).unwrap();
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_EEPROM), [7u8; 4]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (sy, idle) = (find("sy-key").unwrap(), find("idle").unwrap());
        assert_eq!(
            before.eeprom_for(sy),
            Some(("arm/eeprom.bin", &[9u8; 4][..]))
        );
        assert_eq!(after.eeprom_for(sy), Some((SAMPLE_EEPROM, &[7u8; 4][..])));
        assert_eq!(
            after.eeprom_for(idle),
            before.eeprom_for(idle),
            "idle keeps the default"
        );
        assert_ne!(before.fingerprint(sy), after.fingerprint(sy));
        assert_eq!(before.fingerprint(idle), after.fingerprint(idle));
    }

    #[test]
    fn a_scenario_sample_enters_the_fingerprint_of_that_scenario_only() {
        use crate::golden::scenario::{find, SAMPLE_FILE};
        let dir = fake_dir("sample");
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_FILE), [5u8; 8]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(SAMPLE_FILE), [6u8; 8]).unwrap();
        let other = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (sy, smp) = (find("sy-key").unwrap(), find("smp-key").unwrap());
        assert_eq!(before.sample_for(sy), None);
        assert_eq!(after.sample_for(sy), Some(&[5u8; 8][..]));
        assert_eq!(after.sample_for(smp), None, "only sy-key binds a sample");
        assert_ne!(before.fingerprint(sy), after.fingerprint(sy));
        assert_ne!(
            after.fingerprint(sy),
            other.fingerprint(sy),
            "the bytes count"
        );
        assert_eq!(before.fingerprint(smp), after.fingerprint(smp));
    }

    #[test]
    fn a_scenario_piano_enters_the_fingerprint_of_that_scenario_only() {
        use crate::golden::scenario::{find, PIANO_FILE};
        let dir = fake_dir("piano");
        let before = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(PIANO_FILE), [5u8; 8]).unwrap();
        let after = FirmwareWorld::open(&dir).unwrap();
        std::fs::write(dir.join("arm").join(PIANO_FILE), [6u8; 8]).unwrap();
        let other = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (smp, sy) = (find("smp-key").unwrap(), find("sy-key").unwrap());
        assert_eq!(before.piano_for(smp), None);
        assert_eq!(after.piano_for(smp), Some(&[5u8; 8][..]));
        assert_eq!(after.piano_for(sy), None, "only smp-key binds a piano");
        assert_ne!(before.fingerprint(smp), after.fingerprint(smp));
        assert_ne!(
            after.fingerprint(smp),
            other.fingerprint(smp),
            "the bytes count"
        );
        assert_eq!(before.fingerprint(sy), after.fingerprint(sy));
    }

    #[test]
    fn a_non_default_velocity_enters_the_fingerprint_only_when_not_100() {
        use crate::golden::scenario::find;
        let dir = fake_dir("velocity");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let base = find("smp-key").unwrap();
        assert_eq!(
            w.fingerprint(base),
            w.fingerprint(&base.with_velocity(DEFAULT_VELOCITY)),
            "velocity 100 keeps the existing fingerprint"
        );
        assert_ne!(w.fingerprint(base), w.fingerprint(&base.with_velocity(64)));
    }

    #[test]
    fn sy_layers_and_boot_ports_change_the_firmware_fingerprint() {
        use crate::golden::scenario::find;
        let dir = fake_dir("sylayers");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let sc = find("sy-key").unwrap();
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false, false, false),
            w.fingerprint_with_flags(sc, true, false, false, false),
            "a pin made with SY layer B/C routing must not match one made without it"
        );
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false, false, false),
            w.fingerprint_with_flags(sc, false, true, false, false),
            "a pin made with boot_ports must not match one made without it"
        );
        assert_eq!(
            w.fingerprint(sc),
            w.fingerprint_with_flags(
                sc,
                nord_sharc::runner::lle_system::sy_layers_enabled(),
                false,
                crate::golden::synth_tap::enabled(),
                crate::golden::master_clock::enabled()
            ),
            "FirmwareWorld::fingerprint must stay independent of NS4_LLE_BOOT_PORTS"
        );
    }

    #[test]
    fn the_sy_rate_tag_only_concerns_scenarios_that_load_the_sy() {
        use crate::golden::scenario::find;
        assert!(find("sy-key").unwrap().loads("sy"));
        assert!(find("idle").unwrap().loads("sy"));
        assert!(!find("pno-key").unwrap().loads("sy"));
    }

    #[test]
    fn the_synth_tap_changes_the_fingerprint_only_when_on() {
        use crate::golden::scenario::find;
        let dir = fake_dir("synthtap");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let sc = find("pno-key").unwrap();
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false, false, false),
            w.fingerprint_with_flags(sc, false, false, true, false),
            "a pin made with the synth tap must not match one made without it"
        );
        assert_eq!(
            w.fingerprint_with_flags(sc, false, false, false, false),
            w.fingerprint_with_flags(sc, false, false, false, false)
        );
    }

    #[test]
    fn the_master_clock_changes_the_fingerprint_only_when_on() {
        use crate::golden::scenario::find;
        let dir = fake_dir("mclk");
        let w = FirmwareWorld::open(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let sc = find("pno-key").unwrap();
        assert_ne!(
            w.fingerprint_with_flags(sc, false, false, true, false),
            w.fingerprint_with_flags(sc, false, false, true, true),
            "a pin made with the Master Clock feed must not match one made without it"
        );
    }
}
