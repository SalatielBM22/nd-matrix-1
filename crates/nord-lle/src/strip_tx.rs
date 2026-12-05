//! Opt-in model of the serial transmit into the FX core 1 input strip (`NS4_LLE_STRIP_TX`).
//!
//! On the instrument the tone chips send an 80-word block of their data memory over the serial
//! link into one of three receive blocks of FX core 1 (`DM 0xC01BC + 0x28 * n`, strip base read
//! from `DM(0xC02C5)`). Source and receive side use the same 2D geometry (X count 2, XMOD 40
//! words, Y count 40), so the 80 words arrive in order: word `i` of the source lands at word `i`
//! of the receive block. With `from:ADDR:to:BLOCK` the engine copies `DM(ADDR..ADDR+80)` of chip
//! `from` into block `BLOCK` (0 to 2) of chip `to` after every ARM tick, replacing the
//! `NS4_LLE_DM_COPY` aid for this one job.
//!
//! VERIFIED: descriptor geometry from the L2 words (round 42 of
//! `docs/research/lle-fx-stage-install.md`); `+0x68` is word 24 of block 2
//! (`docs/research/lle-core-alias.md`). ASSUMED: the receive blocks overlap (40 words apart,
//! 80 long) and later blocks win; which source feeds which block (only PNO core 1 to block 2 is
//! supported by a measurement); timing per tick, not per serial frame.
use crate::arm::ArmHost;
use crate::engine::LleEngine;

/// Words per transmitted block.
pub const BLOCK_WORDS: u32 = 80;
/// Word distance between the three receive blocks.
pub const BLOCK_STRIDE: u32 = 0x28;
/// DM word that holds the strip base address in FX core 1 (VERIFIED, round 41).
pub const STRIP_PTR: u32 = 0xC_02C5;
/// Strip base when the pointer is still unset (VERIFIED value of B3 and Vox after boot).
pub const STRIP_DEFAULT: u32 = 0xC_01BC;

/// One transmit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tx {
    pub from: String,
    pub addr: u32,
    pub to: String,
    pub block: u32,
}

/// Parses `from:ADDRHEX:to:BLOCK,...`.
pub fn parse(spec: &str) -> Result<Vec<Tx>, String> {
    spec.split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|item| {
            let p: Vec<&str> = item.trim().split(':').collect();
            let bad = || format!("NS4_LLE_STRIP_TX {item:?}: want from:ADDR:to:BLOCK(0..2)");
            if p.len() != 4 {
                return Err(bad());
            }
            let addr = u32::from_str_radix(p[1].trim_start_matches("0x"), 16).map_err(|_| bad())?;
            let block: u32 = p[3].parse().map_err(|_| bad())?;
            if block > 2 {
                return Err(bad());
            }
            Ok(Tx {
                from: p[0].into(),
                addr,
                to: p[2].into(),
                block,
            })
        })
        .collect()
}

impl<A: ArmHost> LleEngine<A> {
    /// Turns the transmits on (replacing earlier ones); fails on an unknown chip name.
    pub fn set_strip_tx(&mut self, txs: &[Tx]) -> Result<(), String> {
        let mut at = Vec::new();
        for t in txs {
            let find = |n: &str| {
                self.node_names()
                    .iter()
                    .position(|x| x == n)
                    .ok_or_else(|| format!("NS4_LLE_STRIP_TX: no chip {n:?}"))
            };
            at.push((find(&t.from)?, t.addr, find(&t.to)?, t.block));
        }
        self.strip_tx = at;
        Ok(())
    }

    /// Runs the transmits once (after each tick, after the alias forward).
    pub(crate) fn forward_strip_tx(&mut self) {
        for i in 0..self.strip_tx.len() {
            let (from, addr, to, block) = self.strip_tx[i];
            let words: Vec<u32> = match self.bus.nodes_mut()[from].core_mut() {
                Some(c) => (0..BLOCK_WORDS)
                    .map(|k| c.dm_read(addr + k).unwrap_or(0))
                    .collect(),
                None => continue,
            };
            if let Some(c) = self.bus.nodes_mut()[to].core_mut() {
                let base = match c.dm_read(STRIP_PTR) {
                    Ok(b) if b != 0 => b,
                    _ => STRIP_DEFAULT,
                };
                for (k, w) in words.iter().enumerate() {
                    let _ = c.dm_write(base + block * BLOCK_STRIDE + k as u32, *w);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_alias::tests::two_chips;

    #[test]
    fn transmits_parse_and_bad_ones_fail() {
        let t = parse("pno2:c0000:fx1:2").unwrap();
        assert_eq!((t[0].addr, t[0].block), (0xC_0000, 2));
        assert!(parse("a:1:b:3").is_err() && parse("a:zz:b:0").is_err() && parse("a").is_err());
    }

    #[test]
    fn a_block_lands_at_its_receive_block_only_when_set() {
        for on in [false, true] {
            let mut e = two_chips();
            if on {
                e.set_strip_tx(&parse("a:b0000:b:2").unwrap()).unwrap();
            }
            let a = e.bus.nodes_mut()[0].core_mut().unwrap();
            let _ = a.dm_write(0xB_0000 + 24, 0x77);
            e.step().unwrap();
            let b = e.bus.nodes_mut()[1].core_mut().unwrap();
            // strip base unset: the default 0xC01BC; word 24 of block 2 is strip +0x68
            let at = STRIP_DEFAULT + 2 * BLOCK_STRIDE + 24;
            assert_eq!(b.dm_read(at), Ok(if on { 0x77 } else { 0 }));
        }
        assert!(two_chips()
            .set_strip_tx(&parse("a:0:zz:0").unwrap())
            .is_err());
    }
}
