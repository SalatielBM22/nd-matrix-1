//! `--sample FILE` of `lle_engine_run`: binds a library `.nsmp4` to every SAMPLE-flagged synth
//! layer of the recalled program (layer A, B or C) and feeds the SY voice ring with its decoded
//! stroke, the way the golden `sy-key` scenario does (`nord_lle::golden::fw`,
//! `docs/research/sample-sy-slots.md`, `docs/research/lle-sy-layers-measured.md`).
//!
//! The ARM has no storage model, so the firmware never loads the sample itself: this is the same
//! stand-in as `BindAtArm` (ASSUMED id 1 for every layer, one stroke for key 60 velocity 100).
//! The file is read at run time and never committed (D20).

use nord_lle::golden::fw::{NOTE, RING_C0, RING_C1, SAMPLE_BIND_TICK};
use nord_lle::sample_pcm::ring_pcm;
use nord_sharc::runner::pcm_feed::PcmFeed;
use std::path::PathBuf;

#[derive(Default)]
pub struct SampleOpts {
    /// `--sample FILE`: the stand-in `.nsmp4`.
    pub file: Option<PathBuf>,
    /// `--sample-bind-after TICK`: ARM tick of the bind (default [`SAMPLE_BIND_TICK`]).
    pub bind_after: Option<u64>,
    /// `--sample-sty`: also send the sample's `sty` DSP tables (`nord_lle::sample_sty`).
    pub sty: bool,
}

impl SampleOpts {
    /// Takes `flag` if it is a sample option: `Ok(false)` for any other.
    pub fn flag(
        &mut self,
        flag: &str,
        value: &mut dyn FnMut() -> Result<String, String>,
    ) -> Result<bool, String> {
        if flag == "--sample-sty" {
            self.sty = true;
            return Ok(true);
        }
        match flag {
            "--sample" => self.file = Some(value()?.into()),
            "--sample-bind-after" => {
                self.bind_after = Some(
                    value()?
                        .parse()
                        .map_err(|e| format!("--sample-bind-after: {e}"))?,
                )
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn is_set(&self) -> bool {
        self.file.is_some() || self.bind_after.is_some() || self.sty
    }

    /// The bind tick: the option, else the golden scenario's tick.
    pub fn tick(&self) -> u64 {
        self.bind_after.unwrap_or(SAMPLE_BIND_TICK)
    }

    /// The sample bytes, read now (`None` without `--sample`).
    pub fn read(&self) -> Result<Option<Vec<u8>>, String> {
        if self.file.is_none() && self.bind_after.is_some() {
            return Err("--sample-bind-after needs --sample".into());
        }
        if self.file.is_none() && self.sty {
            return Err("--sample-sty needs --sample".into());
        }
        self.file
            .as_ref()
            .map(|p| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display())))
            .transpose()
    }
}

/// Gives the `sy` chip the decoded stroke of `sample` as its voice ring (the golden `sy-key`
/// feed). `Err` when the sample does not decode or no chip is named `sy`.
pub fn feed_sy(chips: &mut [nord_lle::engine::ChipNode], sample: &[u8]) -> Result<(), String> {
    let pcm = ring_pcm(sample, NOTE, 100, RING_C0, RING_C1)?;
    let mut fed = false;
    for c in chips.iter_mut().filter(|c| c.name == "sy") {
        fed |= c.node.set_pcm_feeds(vec![PcmFeed::new(0, pcm.clone())]);
    }
    if fed {
        Ok(())
    } else {
        Err("--sample needs an SY chip (SY/core1_sram.bin in the image directory)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(o: &mut SampleOpts, f: &str, v: &str) -> Result<bool, String> {
        o.flag(f, &mut || Ok(v.to_string()))
    }

    #[test]
    fn flags_are_parsed_and_foreign_flags_left_alone() {
        let mut o = SampleOpts::default();
        assert!(!o.is_set());
        assert_eq!(take(&mut o, "--sample", "s.nsmp4"), Ok(true));
        assert_eq!(take(&mut o, "--sample-bind-after", "300"), Ok(true));
        assert_eq!(take(&mut o, "--ticks", "5"), Ok(false));
        assert!(take(&mut o, "--sample-bind-after", "x").is_err());
        assert!(o.is_set());
        assert_eq!(o.tick(), 300);
        assert_eq!(SampleOpts::default().tick(), SAMPLE_BIND_TICK);
    }

    #[test]
    fn a_bind_tick_without_a_file_is_refused_and_a_missing_file_names_itself() {
        let mut o = SampleOpts::default();
        assert_eq!(o.read(), Ok(None));
        o.bind_after = Some(1);
        assert!(o.read().is_err());
        let mut s = SampleOpts::default();
        assert_eq!(take(&mut s, "--sample-sty", "unused"), Ok(true));
        assert!(s.is_set() && s.read().unwrap_err().contains("--sample-sty"));
        o.file = Some("no/such.nsmp4".into());
        assert!(o.read().unwrap_err().contains("no/such.nsmp4"));
    }

    #[test]
    fn feeding_without_an_sy_chip_is_an_error() {
        assert!(feed_sy(&mut [], &[0u8; 4]).is_err());
    }
}
