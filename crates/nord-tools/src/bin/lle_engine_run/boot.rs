//! `--boot-log FILE` and `--volume N` of `lle_engine_run`: the two inputs that make the engine
//! audible at all (decision D265, `docs/research/lle4-live-audio.md`). The Rust `Arm0` installs its
//! fake DSP ports after the boot, so the boot's own DSP messages never reach a chip; the recorded
//! stream (`tools/arm_bulk_tables.py capture` writes `boot_log.jsonl`) is replayed on the first
//! tick instead. The FX master level is 0 until a volume event, so one is injected on request.
//! Without either option the run is the old one (all zero on every program).

use nord_lle::arm::ArmHost;
use nord_lle::load::{master_volume_message, parse_boot_log, BootLogArm};
use std::path::PathBuf;

#[derive(Default)]
pub struct BootOpts {
    pub log: Option<PathBuf>,
    pub volume: Option<u8>,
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
        self.log.is_some() || self.volume.is_some()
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
    fn a_missing_log_is_an_error() {
        let o = BootOpts {
            log: Some("no/such/boot_log.jsonl".into()),
            volume: None,
        };
        assert!(o.messages().is_err());
    }
}
