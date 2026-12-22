//! Opt-in feed of the SY command FIFO while the audio interrupt waits in the ARM claimed flash
//! service (`docs/research/sy-pitch-entry-feed.md`). Off by default: the engine then delivers ARM
//! messages between passes only and the interrupt spins until its step limit.
//!
//! The service loop (`0x1C0869..0x1C0875`) drains the ring on every turn and leaves when
//! `DM(0x93DF6)` reads 0, so the release can only arrive through the ring. This model appends the
//! next queued pairs at the DMA write index, as the external port DMA would.
use crate::core::Core;
use std::collections::VecDeque;

/// First instruction of one turn of the service loop (VERIFIED, `sy.lst` of the v1.66 SY image:
/// `R0 = DM(0x93E20)` at `0x1C0869`, `IF EQ JUMP` out on `DM(0x93DF6)` at `0x1C0875`).
pub const SERVICE_LOOP_TOP: u32 = 0x1C_0869;
/// The service loop's read of the checksum job word `DM(0xB6510)` (VERIFIED, `sy.lst`:
/// `R0 = DM(0xB6510)` at `0x1C08C8`, `IF NE CALL 0x1C09A9`).
pub const CHECKSUM_TEST: u32 = 0x1C_08C8;
/// The checksum job word.
pub const CHECKSUM_GO: u32 = 0xB6510;

/// Drops a pending checksum job and returns whether one was pending. ASSUMED stand-in: the ARM
/// writes the job's list at DM words `0..` while the image points the SY at `DM(0x941F7)`
/// (`DM(0xB6511)`), so the SY would read zero counts and `LCNTR = 0`; how the real hardware joins
/// the two is not known. The job checks the flash and writes to the staging buffer, not to the
/// pitch window (`docs/research/sy-flash-service-hunt.md`).
pub(crate) fn skip_checksum(core: &mut Core) -> Result<bool, String> {
    let bad = |a: u32| format!("bad checksum word address {a:#x}");
    if core.dm_read(CHECKSUM_GO).map_err(bad)? == 0 {
        return Ok(false);
    }
    core.dm_write(CHECKSUM_GO, 0).map_err(bad)?;
    Ok(true)
}

/// Ring length in words. ASSUMED: the gap from the ring base `0x93046` to the flag word
/// `0x932C6`; the listing holds a matching `L0 = 0x280`, its use for this ring is not traced.
pub const RING_WORDS: u32 = 0x280;
/// Pairs appended per turn of the loop. ASSUMED 1, the D275 ARM pair rate.
pub const PAIRS_PER_TURN: usize = 1;

/// The ring as the model sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ring {
    pub base: u32,
    pub index_word: u32,
    pub index_bias: u32,
}

/// Appends up to [`PAIRS_PER_TURN`] queued pairs at the write index and moves it; returns how many.
/// An index outside the ring (no batch was delivered yet) starts at the base.
pub(crate) fn append(
    core: &mut Core,
    ring: Ring,
    queue: &mut VecDeque<(u32, u32)>,
) -> Result<u64, String> {
    let n = queue.len().min(PAIRS_PER_TURN);
    if n == 0 {
        return Ok(0);
    }
    let index = core
        .dm_read(ring.index_word)
        .map_err(|a| format!("bad FIFO index address {a:#x}"))?;
    let mut off = index.wrapping_add(ring.index_bias).wrapping_sub(ring.base);
    if off >= RING_WORDS {
        off = 0;
    }
    for (addr, value) in queue.drain(..n) {
        core.dm_write(ring.base + off, addr)
            .and_then(|()| core.dm_write(ring.base + off + 1, value))
            .map_err(|a| format!("bad FIFO address {a:#x}"))?;
        off = (off + 2) % RING_WORDS;
    }
    core.dm_write(
        ring.index_word,
        (ring.base + off).wrapping_sub(ring.index_bias),
    )
    .map_err(|a| format!("bad FIFO index address {a:#x}"))?;
    Ok(n as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::live_sy::{FIFO_BASE, FIFO_INDEX};
    use crate::runner::live_sy_tests::core_with_rti_vectors;

    const RING: Ring = Ring {
        base: FIFO_BASE,
        index_word: FIFO_INDEX,
        index_bias: 0x8_0000,
    };

    #[test]
    fn pairs_go_behind_the_index_one_per_turn_and_wrap_at_the_ring_end() {
        let mut core = core_with_rti_vectors();
        let last = FIFO_BASE + RING_WORDS - 2;
        core.dm_write(FIFO_INDEX, last - 0x8_0000).unwrap();
        let mut q = VecDeque::from([(0x9_3DF6, 0), (0x9_2414, 7)]);
        assert_eq!(append(&mut core, RING, &mut q).unwrap(), 1);
        assert_eq!(core.dm_read(last).unwrap(), 0x9_3DF6);
        assert_eq!(core.dm_read(FIFO_INDEX).unwrap(), FIFO_BASE - 0x8_0000);
        assert_eq!(append(&mut core, RING, &mut q).unwrap(), 1);
        assert_eq!(core.dm_read(FIFO_BASE).unwrap(), 0x9_2414);
        assert_eq!(core.dm_read(FIFO_BASE + 1).unwrap(), 7);
        assert_eq!(append(&mut core, RING, &mut q).unwrap(), 0);
    }

    #[test]
    fn a_pending_checksum_job_is_dropped_once() {
        let mut core = core_with_rti_vectors();
        assert!(!skip_checksum(&mut core).unwrap());
        core.dm_write(CHECKSUM_GO, 0x2E).unwrap();
        assert!(skip_checksum(&mut core).unwrap());
        assert_eq!(core.dm_read(CHECKSUM_GO).unwrap(), 0);
        assert!(!skip_checksum(&mut core).unwrap());
    }

    #[test]
    fn an_index_outside_the_ring_starts_at_the_base() {
        let mut core = core_with_rti_vectors();
        core.dm_write(FIFO_INDEX, 0).unwrap();
        let mut q = VecDeque::from([(1, 2)]);
        append(&mut core, RING, &mut q).unwrap();
        assert_eq!(core.dm_read(FIFO_BASE + 1).unwrap(), 2);
    }
}
