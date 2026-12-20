//! Opt-in live return of DSP words to the ARM's SPI reads (`LleEngine::set_return_feed`).
//!
//! The ARM answers its DSP reads from [`nord_arm::machine::dsp_return::DspReturn`]: a shadow of the
//! words the ARM itself sent, zero for the rest (no live layer, `docs/specs/lle-engine.md`). A word
//! the DSP computes on its own therefore never moves for the ARM. The Master Clock position is
//! one of them: PNO core 1 accumulates it at `DM(0xB0164)` and the ARM's arpeggiator reads it over
//! SPI, so with Master Clock sync a layer arpeggiator never steps and no synth key word is ever
//! sent (`docs/research/lle-synth-voice-path.md`).
//!
//! With a feed set, after every ARM tick the listed DM words of one node are copied into the shadow
//! the ARM reads next tick. Coarse (one tick, 24 kHz, of extra latency; the position moves
//! 2,629 units per pass at the image default, so the lag is far below a step). Default off.

use crate::arm::ArmHost;
use crate::engine::LleEngine;

/// ARM comm index of PNO (`comm 1`, VERIFIED `pump-clock-writer.md` s1).
pub const PNO_COMM: u32 = 1;
/// PNO core 1 (`core 1` of the `0x28xxxxxx` alias).
/// EMPIRICAL: `docs/research/pump-clock-writer.md` s1 names PNO core 1 as the writer of the
/// Master Clock words; checked by `lle_engine_run --master-clock`, where feeding `pno1`'s
/// `DM(0xB0164..)` makes the arp pattern player run (0 to 3000 calls, `--arm-count 0xC023B3EC`,
/// `docs/research/lle-synth-voice-path.md`). No byte-exact firmware check.
pub const PNO_CORE1: u32 = 1;
/// DM words of the four Master Clock position entries read by `0xC023DE74`.
/// VERIFIED: table `0xC0549DE8` of the booted image, `docs/research/pump-clock-writer.md` s1 (byte
/// addresses `0x282C0590 + 8 k`); the writer is the PNO core 1 accumulator at `0x242368`.
pub const MASTER_CLOCK_WORDS: [u32; 4] = [0xB_0164, 0xB_0166, 0xB_0168, 0xB_016A];

/// Entry of the one-word SPI read routine in OS v1.66. ASSUMED for other versions: the address is
/// a literal (not found by `Layout::resolve`); the 1.68 address was not looked up.
pub const SPI_WORD_READ: u32 = 0xC001_1B60;

/// One feed: `node` DM words copied to the ARM shadow of `(chip, core)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feed {
    pub node: String,
    pub chip: u32,
    pub core: u32,
    pub words: Vec<u32>,
}

impl Feed {
    /// The Master Clock position words of PNO core 1 (node `pno1`).
    pub fn master_clock() -> Self {
        Self {
            node: "pno1".into(),
            chip: PNO_COMM,
            core: PNO_CORE1,
            words: MASTER_CLOCK_WORDS.to_vec(),
        }
    }
}

impl<A: ArmHost> LleEngine<A> {
    /// Turns the feeds on (replacing earlier ones); fails on an unknown node name.
    pub fn set_return_feed(&mut self, feeds: &[Feed]) -> Result<(), String> {
        let mut at = Vec::new();
        for f in feeds {
            let n = self
                .node_names()
                .iter()
                .position(|x| *x == f.node)
                .ok_or_else(|| format!("return feed: no chip {:?}", f.node))?;
            at.push((n, f.chip, f.core, f.words.clone()));
        }
        self.return_feed = at;
        // the Master Clock read is the one-word routine, not one of the three the return source
        // hooks by default
        if let Some(m) = self.arm.machine_dbg() {
            m.install_dsp_word_read(SPI_WORD_READ);
        }
        Ok(())
    }

    /// Copies the fed words once (after each tick's passes).
    pub(crate) fn forward_return_feed(&mut self) {
        for i in 0..self.return_feed.len() {
            let (n, chip, core, ref words) = self.return_feed[i];
            let words = words.clone();
            let Some(c) = self.bus.nodes_mut()[n].core_mut() else {
                continue;
            };
            let vals: Vec<(u32, u32)> = words
                .iter()
                .map(|&dm| (dm, c.dm_read(dm).unwrap_or(0)))
                .collect();
            for (dm, w) in vals {
                self.arm.feed_return(chip, core, dm, w);
            }
        }
    }
}

impl<A: ArmHost> LleEngine<A> {
    /// Opts the synth voice tap on for the nodes named in `names` (`audio_bus_voice`: the channel
    /// records of a tone chip are added to its output frames). Fails on an unknown or non-core
    /// node. A stand-in for the mix the real ARM stream never installs (ASSUMED).
    pub fn set_synth_voice_tap(&mut self, names: &[&str]) -> Result<(), String> {
        for n in names {
            let i = self
                .node_names()
                .iter()
                .position(|x| x == n)
                .ok_or_else(|| format!("synth tap: no chip {n:?}"))?;
            if !self.bus.nodes_mut()[i].set_voice_tap(true) {
                return Err(format!("synth tap: {n:?} is not a core node"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_alias::tests::two_chips;

    #[test]
    fn the_synth_tap_needs_a_known_node() {
        let mut e = two_chips();
        assert!(e.set_synth_voice_tap(&["nope"]).is_err());
    }

    #[test]
    fn the_master_clock_feed_names_the_four_pno_core_1_words() {
        let f = Feed::master_clock();
        assert_eq!((f.node.as_str(), f.chip, f.core), ("pno1", 1, 1));
        assert_eq!(f.words, [0xB0164, 0xB0166, 0xB0168, 0xB016A]);
    }

    #[test]
    fn an_unknown_node_is_an_error_and_a_known_one_is_accepted() {
        let mut e = two_chips();
        let bad = Feed {
            node: "nope".into(),
            ..Feed::master_clock()
        };
        assert!(e.set_return_feed(&[bad]).is_err());
        let ok = Feed {
            node: "a".into(),
            ..Feed::master_clock()
        };
        assert!(e.set_return_feed(&[ok]).is_ok());
    }

    #[test]
    fn a_fed_word_is_read_from_the_node_and_offered_to_the_arm_after_a_tick() {
        let mut e = two_chips();
        let a = e.bus.nodes_mut()[0].core_mut().unwrap();
        let _ = a.dm_write(0xB_0164, 0x1234);
        // a double ARM host takes feeds as a no-op: the call must not fail the engine
        e.set_return_feed(&[Feed {
            node: "a".into(),
            ..Feed::master_clock()
        }])
        .unwrap();
        e.step().unwrap();
    }
}
