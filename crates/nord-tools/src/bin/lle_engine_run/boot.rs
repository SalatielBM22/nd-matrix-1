//! `--boot-log FILE` and `--volume N` of `lle_engine_run`: the two inputs that make the engine
//! audible at all (decision D265, `docs/research/lle4-live-audio.md`). The Rust `Arm0` installs its
//! fake DSP ports after the boot, so the boot's own DSP messages never reach a chip; the recorded
//! stream (`tools/arm_bulk_tables.py capture` writes `boot_log.jsonl`) is replayed on the first
//! tick instead. The FX master level is 0 until a volume event, so one is injected on request.
//! Without either option the run is the old one (all zero on every program).

use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::load::{master_volume_message, parse_boot_log, BootLogArm};
use nord_lle::sound_bind::bind_library_with_options;
use std::path::PathBuf;

#[derive(Default)]
pub struct BootOpts {
    pub log: Option<PathBuf>,
    pub volume: Option<u8>,
    /// `--library FILE [--library-entry N]`: a piano `.npno` served to the ARM and bound to layer 0
    /// after boot (`nord_lle::sound_bind`). Read at run time, never committed (D20).
    pub library: Option<PathBuf>,
    pub library_entry: Option<u32>,
    /// Optional second sound entry selected with method argument 1, for OQ50 measurement.
    pub library_second: Option<PathBuf>,
    pub library_entry_second: Option<u32>,
    /// Do not install the harness's ASSUMED immediate DSP-ready responses.
    pub no_dsp_ready: bool,
}

impl BootOpts {
    /// Takes `flag` if it is a boot option (`value` yields its value): `Ok(false)` for any other.
    pub fn flag(
        &mut self,
        flag: &str,
        value: &mut dyn FnMut() -> Result<String, String>,
    ) -> Result<bool, String> {
        match flag {
            "--boot-log" => self.log = Some(value()?.into()),
            "--library" => self.library = Some(value()?.into()),
            "--library-entry" => {
                self.library_entry = Some(
                    value()?
                        .parse()
                        .map_err(|e| format!("--library-entry: {e}"))?,
                );
            }
            "--library-second" => self.library_second = Some(value()?.into()),
            "--library-entry-second" => {
                self.library_entry_second = Some(
                    value()?
                        .parse()
                        .map_err(|e| format!("--library-entry-second: {e}"))?,
                );
            }
            "--no-dsp-ready" => self.no_dsp_ready = true,
            "--volume" => {
                let v: u8 = value()?.parse().map_err(|e| format!("--volume: {e}"))?;
                if v > 127 {
                    return Err("--volume is 0..=127".into());
                }
                self.volume = Some(v);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// True when either option was given.
    pub fn is_set(&self) -> bool {
        self.log.is_some()
            || self.volume.is_some()
            || self.library.is_some()
            || self.library_second.is_some()
    }

    /// The messages to hand the engine before the ARM's own: the recorded boot stream, then the
    /// volume event. Empty when neither option was given.
    pub fn messages(&self) -> Result<Vec<nord_arm::machine::grouper::Message>, String> {
        let mut m = match &self.log {
            Some(p) => parse_boot_log(
                &std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
            ),
            None => Vec::new(),
        };
        if let Some(v) = self.volume {
            m.push(master_volume_message(v));
        }
        Ok(m)
    }

    /// Serves and binds library files on the booted `arm` (no-op without one); returns the report
    /// line to print.
    pub fn prepare(&self, arm: &mut Arm0) -> Result<Option<String>, String> {
        if self.library.is_none() && self.library_second.is_some() {
            return Err("--library-second requires --library".into());
        }
        let Some(p) = &self.library else {
            return Ok(None);
        };
        let raw = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let entry = self.library_entry.unwrap_or(1);
        let r = bind_library_with_options(&mut arm.machine, &raw, entry, 0, 0, !self.no_dsp_ready)?;
        let mut report = format!(
            "library entry {entry}: load status {}, select returns {:#x}, [core+4] = {:#010x}{}",
            r.load_status,
            r.select_result,
            r.bound,
            if r.bound == 0 { " (NOT bound)" } else { "" }
        );
        if let Some(path) = &self.library_second {
            let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let entry = self.library_entry_second.unwrap_or(2);
            let r =
                bind_library_with_options(&mut arm.machine, &raw, entry, 0, 1, !self.no_dsp_ready)?;
            use std::fmt::Write as _;
            let _ = write!(
                report,
                "; second select entry {entry}, arg 1: load status {}, select returns {:#x}, [core+4] = {:#010x}, [core+8] = {:#010x}{}",
                r.load_status,
                r.select_result,
                r.bound,
                arm.machine.read32(r.core + 8),
                if r.bound == 0 { " (NOT bound)" } else { "" }
            );
        }
        Ok(Some(report))
    }

    /// `arm` wrapped so the messages of [`Self::messages`] arrive on the first tick (unchanged
    /// when there are none).
    pub fn wrap<A: ArmHost + 'static>(&self, arm: A) -> Result<Box<dyn ArmHost>, String> {
        let m = self.messages()?;
        Ok(if m.is_empty() {
            Box::new(arm)
        } else {
            Box::new(BootLogArm::new(arm, m))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(o: &mut BootOpts, f: &str, v: &str) -> Result<bool, String> {
        o.flag(f, &mut || Ok(v.to_string()))
    }

    #[test]
    fn flags_are_parsed_and_foreign_flags_left_alone() {
        let mut o = BootOpts::default();
        assert_eq!(take(&mut o, "--volume", "127"), Ok(true));
        assert_eq!(take(&mut o, "--boot-log", "x.jsonl"), Ok(true));
        assert_eq!(
            (o.volume, o.log.as_deref()),
            (Some(127), Some("x.jsonl".as_ref()))
        );
        assert_eq!(take(&mut o, "--ticks", "5"), Ok(false));
        assert!(take(&mut o, "--volume", "128").is_err());
        assert!(take(&mut o, "--volume", "x").is_err());
    }

    #[test]
    fn no_option_gives_no_messages_and_volume_alone_gives_one() {
        let mut o = BootOpts::default();
        assert!(o.messages().unwrap().is_empty());
        o.volume = Some(127);
        assert_eq!(o.messages().unwrap().len(), 1);
    }

    #[test]
    fn a_log_file_and_volume_are_replayed_in_order_through_wrap() {
        use nord_lle::arm::FakeArm;
        let dir = std::env::temp_dir().join(format!("a52_boot_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("boot_log.jsonl");
        std::fs::write(
            &f,
            concat!(
                "{\"phase\": \"boot\", \"comm\": 3, \"path\": 1, \"w1\": \"0x92406\", \"w2\": \"0x2a\", \"pc\": \"0x10\"}
",
                "{\"phase\": \"settle 1\", \"comm\": 1, \"path\": 1, \"w1\": \"0x1\", \"w2\": \"0x2\"}
"
            ),
        )
        .unwrap();
        let o = BootOpts {
            log: Some(f),
            volume: Some(127),
            ..BootOpts::default()
        };
        assert!(o.is_set());
        let mut arm = o.wrap(FakeArm::default()).unwrap();
        let mut out = Vec::new();
        arm.take_messages(&mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(
            (out[0].comm, out[0].word1, out[0].word2),
            (3, 0x92406, 0x2a)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn library_flags_parse_and_count_as_boot_options() {
        let mut o = BootOpts::default();
        assert_eq!(take(&mut o, "--library", "c.npno"), Ok(true));
        assert_eq!(take(&mut o, "--library-entry", "3"), Ok(true));
        assert!(o.is_set());
        assert_eq!(
            (o.library_entry, o.library.as_deref()),
            (Some(3), Some("c.npno".as_ref()))
        );
        assert!(take(&mut o, "--library-entry", "x").is_err());
        assert_eq!(take(&mut o, "--library-second", "b.npno"), Ok(true));
        assert_eq!(take(&mut o, "--library-entry-second", "4"), Ok(true));
        assert!(take(&mut o, "--library-entry-second", "x").is_err());
        assert_eq!(take(&mut o, "--no-dsp-ready", ""), Ok(true));
    }

    #[test]
    fn a_missing_log_is_an_error() {
        let o = BootOpts {
            log: Some("no/such/boot_log.jsonl".into()),
            volume: None,
            ..BootOpts::default()
        };
        assert!(o.messages().is_err());
    }

    fn fixture_arm() -> Arm0 {
        Arm0::from_booted(nord_lle::sound_bind::synthetic_machine(), 0)
    }

    #[test]
    fn prepare_without_a_library_does_nothing() {
        let mut arm = fixture_arm();
        assert_eq!(BootOpts::default().prepare(&mut arm), Ok(None));
        assert!(arm.machine.library.is_none());
    }

    #[test]
    fn prepare_reads_the_file_serves_it_and_reports_the_bind() {
        let dir = std::env::temp_dir().join(format!("a52_lib_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("synthetic.npno");
        let mut raw = vec![0u8; 0x60];
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        std::fs::write(&f, &raw).unwrap();
        let o = BootOpts {
            library: Some(f),
            library_entry: Some(3),
            ..BootOpts::default()
        };
        let mut arm = fixture_arm();
        let line = o.prepare(&mut arm).unwrap().expect("a report line");
        assert!(line.contains("entry 3"), "{line}");
        assert!(line.contains("[core+4] = 0x00000003"), "{line}");
        assert!(!line.contains("NOT bound"), "{line}");
        let lib = arm.machine.library.as_ref().unwrap();
        assert_eq!((lib.lookups, lib.reads, lib.served), (1, 1, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prepare_names_a_missing_library_file() {
        let o = BootOpts {
            library: Some("no/such/file.npno".into()),
            ..BootOpts::default()
        };
        let e = o.prepare(&mut fixture_arm()).unwrap_err();
        assert!(e.contains("no/such/file.npno"), "{e}");
    }

    #[test]
    fn second_library_requires_a_first_library() {
        let opts = BootOpts {
            library_second: Some("second.npno".into()),
            ..BootOpts::default()
        };
        assert!(opts
            .prepare(&mut fixture_arm())
            .unwrap_err()
            .contains("requires --library"));
    }

    fn synthetic_npno(dir: &std::path::Path, name: &str) -> PathBuf {
        let f = dir.join(name);
        let mut raw = vec![0u8; 0x60];
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        std::fs::write(&f, &raw).unwrap();
        f
    }

    #[test]
    fn prepare_binds_a_second_entry_with_select_argument_one() {
        let dir = std::env::temp_dir().join(format!("a52_lib2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let o = BootOpts {
            library: Some(synthetic_npno(&dir, "a.npno")),
            library_entry: Some(3),
            library_second: Some(synthetic_npno(&dir, "b.npno")),
            library_entry_second: Some(4),
            ..BootOpts::default()
        };
        let mut arm = fixture_arm();
        let line = o.prepare(&mut arm).unwrap().expect("a report line");
        assert!(line.contains("second select entry 4, arg 1"), "{line}");
        assert!(
            line.contains("[core+4] = 0x00000004, [core+8] = 0x00000001"),
            "{line}"
        );
        assert_eq!(arm.machine.library.as_ref().unwrap().files.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_dsp_ready_leaves_the_ready_hooks_out() {
        let dir = std::env::temp_dir().join(format!("a52_nordy_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mk = |no_dsp_ready| BootOpts {
            library: Some(synthetic_npno(&dir, "c.npno")),
            no_dsp_ready,
            ..BootOpts::default()
        };
        let (mut with, mut without) = (fixture_arm(), fixture_arm());
        mk(false).prepare(&mut with).unwrap();
        mk(true).prepare(&mut without).unwrap();
        let (gpio, status) = (
            nord_lle::sound_bind::GPIO_POLL_PC,
            nord_lle::sound_bind::STATUS_POLL_PC,
        );
        assert!(with.machine.has_hook(gpio) && with.machine.has_hook(status));
        assert!(!without.machine.has_hook(gpio) && !without.machine.has_hook(status));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
