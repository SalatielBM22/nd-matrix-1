//! `--boot-log FILE` and `--volume N` of `lle_engine_run`: the two inputs that make the engine
//! audible at all (decision D265, `docs/research/lle4-live-audio.md`). The Rust `Arm0` installs its
//! fake DSP ports after the boot, so the boot's own DSP messages never reach a chip; the recorded
//! stream (`tools/arm_bulk_tables.py capture` writes `boot_log.jsonl`) is replayed on the first
//! tick instead. The FX master level is 0 until a volume event, so one is injected on request.
//! Without either option the run is the old one (all zero on every program).

use nord_lle::arm::ArmHost;
use nord_lle::load::{master_volume_message, parse_boot_log, BootLogArm};
use nord_lle::sound_bind::PianoLayer;
use std::path::PathBuf;

/// Parses the numeric value of `flag`.
fn parse_num<T: std::str::FromStr>(flag: &str, v: &str) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    v.parse().map_err(|e| format!("{flag}: {e}"))
}

#[derive(Debug)]
pub struct PianoBinding {
    pub bytes: Vec<u8>,
    pub entry: u32,
    pub layer: PianoLayer,
    pub select_arg: u32,
}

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
    pub library_bind_after: Option<u64>,
    pub library_layer: PianoLayer,
    /// Do not install the harness's ASSUMED immediate DSP-ready responses.
    pub no_dsp_ready: bool,
    /// Capture the real EMIFA DSP port writes emitted during `Arm0` boot recall
    /// (`NS4_LLE_BOOT_PORTS=1`, default off).
    pub keep_boot_ports: bool,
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
                self.library_entry = Some(parse_num("--library-entry", &value()?)?)
            }
            "--library-second" => self.library_second = Some(value()?.into()),
            "--library-bind-after" => {
                self.library_bind_after = Some(parse_num("--library-bind-after", &value()?)?)
            }
            "--library-layer" => {
                self.library_layer = match value()?.to_ascii_uppercase().as_str() {
                    "A" => PianoLayer::A,
                    "B" => PianoLayer::B,
                    v => return Err(format!("--library-layer {v:?}: expected A or B")),
                }
            }
            "--library-entry-second" => {
                self.library_entry_second = Some(parse_num("--library-entry-second", &value()?)?)
            }
            "--no-dsp-ready" => self.no_dsp_ready = true,
            "--keep-boot-ports" => self.keep_boot_ports = true,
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

    /// Resolves `--keep-boot-ports` together with `NS4_LLE_BOOT_PORTS`, rejecting combinations
    /// with `--boot-log` that would double-deliver the boot-recall DSP words.
    pub fn resolve_keep_boot_ports(&self, env_val: Option<&str>) -> Result<bool, String> {
        let keep = self.keep_boot_ports || nord_lle::boot_ports::parse_env(env_val);
        if keep && self.log.is_some() {
            return Err(
                "--keep-boot-ports / NS4_LLE_BOOT_PORTS cannot be combined with --boot-log (boot-recall words would be delivered twice)"
                    .into(),
            );
        }
        Ok(keep)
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

    /// Loads bind requests from disk. The actual firmware calls run after setup ticks.
    pub fn prepare(&self) -> Result<Vec<PianoBinding>, String> {
        if self.library.is_none() && self.library_second.is_some() {
            return Err("--library-second requires --library".into());
        }
        let Some(p) = &self.library else {
            return Ok(Vec::new());
        };
        let raw = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let entry = self.library_entry.unwrap_or(1);
        let mut requests = vec![PianoBinding {
            bytes: raw,
            entry,
            layer: self.library_layer,
            select_arg: 0,
        }];
        if let Some(path) = &self.library_second {
            let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            requests.push(PianoBinding {
                bytes: raw,
                entry: self.library_entry_second.unwrap_or(2),
                layer: self.library_layer,
                select_arg: 1,
            });
        }
        Ok(requests)
    }

    pub fn bind_after(&self) -> u64 {
        self.library_bind_after.unwrap_or(900)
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

/// Serves and selects every request on `arm` at ARM tick `tick` (after the firmware's setup, the
/// library bind of a52-library-bind s6); one report line per request. `dsp_ready` installs the
/// harness's ASSUMED GPIO/status ready hooks.
pub fn bind_all(
    arm: &mut dyn ArmHost,
    bindings: &[PianoBinding],
    dsp_ready: bool,
    tick: u64,
) -> Result<Vec<String>, String> {
    bindings
        .iter()
        .map(|b| {
            let report = arm.bind_piano(&b.bytes, b.entry, b.layer, b.select_arg, dsp_ready)?;
            Ok(format!(
                "library entry {} layer {:?} bound at ARM tick {tick}: {report}",
                b.entry, b.layer
            ))
        })
        .collect()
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
        assert_eq!(take(&mut o, "--library-bind-after", "900"), Ok(true));
        assert_eq!(take(&mut o, "--library-layer", "b"), Ok(true));
        assert!(o.is_set());
        assert_eq!(
            (o.library_entry, o.library.as_deref()),
            (Some(3), Some("c.npno".as_ref()))
        );
        assert_eq!(o.library_bind_after, Some(900));
        assert_eq!(o.library_layer, PianoLayer::B);
        assert!(take(&mut o, "--library-entry", "x").is_err());
        assert_eq!(take(&mut o, "--library-second", "b.npno"), Ok(true));
        assert_eq!(take(&mut o, "--library-entry-second", "4"), Ok(true));
        assert!(take(&mut o, "--library-entry-second", "x").is_err());
        assert_eq!(take(&mut o, "--no-dsp-ready", ""), Ok(true));
        assert_eq!(take(&mut o, "--keep-boot-ports", ""), Ok(true));
        assert!(o.keep_boot_ports);
    }

    #[test]
    fn resolve_keep_boot_ports_enforces_strict_env_and_rejects_boot_log() {
        let o = BootOpts::default();
        assert_eq!(o.resolve_keep_boot_ports(None), Ok(false));
        assert_eq!(o.resolve_keep_boot_ports(Some("0")), Ok(false));
        assert_eq!(o.resolve_keep_boot_ports(Some("maybe")), Ok(false));
        assert_eq!(o.resolve_keep_boot_ports(Some("1")), Ok(true));
        assert_eq!(o.resolve_keep_boot_ports(Some("true")), Ok(true));
        assert_eq!(o.resolve_keep_boot_ports(Some("yes")), Ok(true));
        let cli = BootOpts {
            keep_boot_ports: true,
            ..BootOpts::default()
        };
        assert_eq!(cli.resolve_keep_boot_ports(None), Ok(true));
        let conflict = BootOpts {
            log: Some("boot_log.jsonl".into()),
            keep_boot_ports: true,
            ..BootOpts::default()
        };
        assert!(conflict
            .resolve_keep_boot_ports(None)
            .unwrap_err()
            .contains("delivered twice"));
        let env_conflict = BootOpts {
            log: Some("boot_log.jsonl".into()),
            ..BootOpts::default()
        };
        assert!(env_conflict
            .resolve_keep_boot_ports(Some("1"))
            .unwrap_err()
            .contains("delivered twice"));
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

    #[test]
    fn prepare_without_a_library_does_nothing() {
        assert!(BootOpts::default().prepare().unwrap().is_empty());
    }

    #[test]
    fn prepare_reads_the_file_for_deferred_binding() {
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
        let requests = o.prepare().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].entry, 3);
        assert_eq!(requests[0].layer, PianoLayer::A);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prepare_names_a_missing_library_file() {
        let o = BootOpts {
            library: Some("no/such/file.npno".into()),
            ..BootOpts::default()
        };
        let e = o.prepare().unwrap_err();
        assert!(e.contains("no/such/file.npno"), "{e}");
    }

    #[test]
    fn second_library_requires_a_first_library() {
        let opts = BootOpts {
            library_second: Some("second.npno".into()),
            ..BootOpts::default()
        };
        assert!(opts.prepare().unwrap_err().contains("requires --library"));
    }

    fn synthetic_npno(dir: &std::path::Path, name: &str) -> PathBuf {
        let f = dir.join(name);
        let mut raw = vec![0u8; 0x60];
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        std::fs::write(&f, &raw).unwrap();
        f
    }

    #[test]
    fn prepare_returns_the_second_entry_with_select_argument_one() {
        let dir = std::env::temp_dir().join(format!("a52_lib2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let o = BootOpts {
            library: Some(synthetic_npno(&dir, "a.npno")),
            library_entry: Some(3),
            library_second: Some(synthetic_npno(&dir, "b.npno")),
            library_entry_second: Some(4),
            library_layer: PianoLayer::B,
            ..BootOpts::default()
        };
        let r = o.prepare().unwrap();
        assert_eq!(
            r.iter()
                .map(|b| (b.entry, b.select_arg, b.layer))
                .collect::<Vec<_>>(),
            [(3, 0, PianoLayer::B), (4, 1, PianoLayer::B)]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn fixture_arm() -> nord_lle::arm::Arm0 {
        nord_lle::arm::Arm0::from_booted(nord_lle::sound_bind::synthetic_machine(), 0)
    }

    fn binding(entry: u32, select_arg: u32) -> PianoBinding {
        let mut bytes = vec![0u8; 0x60];
        bytes[0x2C..0x30].copy_from_slice(b"CNSP");
        PianoBinding {
            bytes,
            entry,
            layer: PianoLayer::A,
            select_arg,
        }
    }

    #[test]
    fn bind_all_binds_each_request_and_names_tick_entry_layer_and_result() {
        let mut arm = fixture_arm();
        let lines = bind_all(&mut arm, &[binding(3, 0), binding(4, 1)], true, 900).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0].contains("entry 3 layer A bound at ARM tick 900"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains("entry 4"), "{}", lines[1]);
        let lib = arm.machine.library.as_ref().unwrap();
        assert_eq!(lib.files.len(), 2);
        // the fixture select stores the select argument of the second request at [core+8]
        let core = 0x9000_0130; // fixture manager 0x9000_0100 + CORE_FROM_MANAGER
        assert_eq!(arm.machine.read32(core + 8), 1);
    }

    #[test]
    fn no_dsp_ready_leaves_the_ready_hooks_out() {
        use nord_lle::sound_bind::{GPIO_POLL_PC, STATUS_POLL_PC};
        let (mut with, mut without) = (fixture_arm(), fixture_arm());
        bind_all(&mut with, &[binding(3, 0)], true, 0).unwrap();
        bind_all(&mut without, &[binding(3, 0)], false, 0).unwrap();
        assert!(with.machine.has_hook(GPIO_POLL_PC) && with.machine.has_hook(STATUS_POLL_PC));
        assert!(
            !without.machine.has_hook(GPIO_POLL_PC) && !without.machine.has_hook(STATUS_POLL_PC)
        );
    }

    #[test]
    fn a_host_that_cannot_bind_reports_it_and_the_default_bind_tick_is_900() {
        let mut fake = nord_lle::arm::FakeArm::default();
        assert!(bind_all(&mut fake, &[binding(1, 0)], true, 0)
            .unwrap_err()
            .contains("cannot bind"));
        assert_eq!(BootOpts::default().bind_after(), 900);
        let o = BootOpts {
            library_bind_after: Some(0),
            ..BootOpts::default()
        };
        assert_eq!(o.bind_after(), 0);
    }
}
