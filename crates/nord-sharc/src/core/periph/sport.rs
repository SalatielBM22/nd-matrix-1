//! SPORT audio DMA of the ADSP-2157x, opt-in (`Core::enable_sport_dma`, `sharc-org --sport-dma`).
//!
//! The eight SPORT channels (`DMA0..7` at `0x3102_2000 + 0x80 n`) are register-only in [`super::Sc57x`]
//! until this model is switched on. Then each channel moves one work unit per [`Sc57x::sport_clock`]
//! call (the harness calls it once per DSP pass: ASSUMED pacing, the wire clock is not modelled):
//! a transmit channel reads its unit from memory into [`Sport::tx`], a receive channel writes the
//! words queued in [`Sport::rx`] into memory.
//!
//! DMA addresses in `0x2800_0000..0x2900_0000` are the global byte view of both cores' data memory:
//! `DM(w)` of core 1 is byte `0x2800_0000 + 4w` and of core 2 byte `0x2880_0000 + 4w` (word address
//! `0x0A00_0000 + w` and `0x0A20_0000 + w`). ASSUMED: `docs/research/oq36-pno-fx-transfer.md`
//! (D353) records FX receive descriptors that step by `0x800000` bytes between the two cores, a
//! firmware read with no reproducible command; the `0x2800_0000` base and the size of each
//! window are not recorded. A run on a real bank (not done) would confirm them. [`global_to_dm`] maps such an address onto the memory of the core
//! that owns the channel, or onto the other core's window address (served by the device store and
//! the LLE core alias, D287) otherwise.
//!
//! Tag: the descriptor decoding is the existing list/2D model of `dma.rs` (EMPIRICAL there); the
//! one-unit-per-clock pacing and the global mapping of other chips' memory are ASSUMED.
use super::dma::Port;
use std::collections::VecDeque;
use std::ops::Range;

/// Global byte window of the two cores' data memory (ASSUMED, see the module docs).
pub const GLOBAL: Range<u32> = 0x2800_0000..0x2900_0000;
/// Word address of `DM(0)` of core 1 and core 2 in the global word map (ASSUMED, as [`GLOBAL`]).
pub const CORE_BASE: [u32; 2] = [0x0A00_0000, 0x0A20_0000];
/// Words of one core's data memory window.
const WINDOW_WORDS: u32 = 0x20_0000;

/// Word queues of one SPORT channel.
#[derive(Default, Debug)]
pub struct Sport {
    /// Words waiting for a receive channel.
    pub rx: VecDeque<u32>,
    /// Words a transmit channel has read from memory, in wire order.
    pub tx: Vec<u32>,
}

impl Port for Sport {
    fn rx_pop(&mut self) -> Option<u32> {
        self.rx.pop_front()
    }
    fn tx_push(&mut self, w: u32) {
        self.tx.push(w);
    }
}

/// Maps a global byte address onto the word address `Core::dm_read` takes for the core `own`
/// (0 or 1); `addr` must lie in [`GLOBAL`] (the only caller checks): its own data memory becomes
/// `DM(w)`, the other core's window stays the global word address.
pub fn global_to_dm(addr: u32, own: usize) -> u32 {
    let w = addr >> 2;
    let base = CORE_BASE[own.min(1)];
    if w.wrapping_sub(base) < WINDOW_WORDS {
        w - base
    } else {
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_addresses_of_the_own_core_become_dm_words_and_the_other_core_stays_global() {
        // FX core 1 receive address of D353 and the step to core 2
        assert_eq!(global_to_dm(0x2830_08C0, 0), 0xC_0230);
        assert_eq!(global_to_dm(0x28B0_08C0, 0), 0x0A2C_0230);
        assert_eq!(global_to_dm(0x28B0_08C0, 1), 0xC_0230);
    }

    #[test]
    fn the_port_queues_words_in_order() {
        let mut s = Sport::default();
        s.rx.extend([3, 4]);
        assert_eq!(
            (s.rx_pop(), s.rx_pop(), s.rx_pop()),
            (Some(3), Some(4), None)
        );
        s.tx_push(9);
        assert_eq!(s.tx, vec![9]);
    }
}

#[cfg(test)]
mod dma_tests {
    use super::super::sc57x::Sc57x;
    use super::super::Bus;
    use std::collections::HashMap;

    /// Word-addressed memory standing for `Core::dm_read` / `dm_write`.
    #[derive(Default)]
    struct Dm(HashMap<u32, u32>);
    impl Bus for Dm {
        fn read32(&mut self, a: u32) -> u32 {
            self.0.get(&a).copied().unwrap_or(0)
        }
        fn write32(&mut self, a: u32, v: u32) {
            self.0.insert(a, v);
        }
    }

    const SPORT2A: u32 = 0x3102_2200;

    /// The PNO core 2 transmit descriptor of D353 (`cfg 0x04A64225`, x 2, xmod 0xA0, y 40,
    /// ymod -0x9C) in L2, then the channel started with its list pointer.
    fn arm_tx(s: &mut Sc57x, ext: &mut Dm, desc: u32, next: u32, start: u32) {
        for (k, w) in [next, start, 0x04A6_4225, 2, 0xA0, 40, (-0x9Ci32) as u32]
            .into_iter()
            .enumerate()
        {
            s.write(desc + 4 * k as u32, w, ext);
        }
        s.write(SPORT2A, desc, ext); // DSCPTR_NXT
        s.write(SPORT2A + 8, 0x04A6_4225, ext); // CFG: list, NDSIZE 6, EN
    }

    #[test]
    fn the_sport_channel_does_nothing_until_the_model_is_on_and_clocked() {
        let (mut s, mut ext) = (Sc57x::new(1), Dm::default());
        arm_tx(&mut s, &mut ext, 0x2000_40C8, 0x2000_40C8, 0x28AC_0000);
        s.sport_clock(&mut ext);
        assert!(s.sports[4].tx.is_empty(), "off by default");
        s.enable_sport_dma();
        assert!(
            s.sports[4].tx.is_empty(),
            "arming moves nothing, the clock does"
        );
    }

    #[test]
    fn the_d353_transmit_descriptor_sends_two_interleaved_40_word_blocks_per_clock() {
        let (mut s, mut ext) = (Sc57x::new(1), Dm::default());
        // PNO core 2 data: block A at DM(0xB0000..), block B at +0x28 words (0xA0 bytes)
        for k in 0..80u32 {
            ext.0.insert(0xB_0000 + k, 0x100 + k);
        }
        arm_tx(&mut s, &mut ext, 0x2000_40C8, 0x2000_40C8, 0x28AC_0000);
        s.enable_sport_dma();
        s.sport_clock(&mut ext);
        let want: Vec<u32> = (0..40u32)
            .flat_map(|y| [0x100 + y, 0x100 + 40 + y])
            .collect();
        assert_eq!(
            s.sports[4].tx, want,
            "x steps 0xA0 bytes, the row end moves by ymod"
        );
        s.sport_clock(&mut ext);
        assert_eq!(
            s.sports[4].tx.len(),
            160,
            "the ring descriptor repeats one unit per clock"
        );
        assert_ne!(
            s.read(SPORT2A + 0x30).unwrap() & 1,
            0,
            "INT in the descriptor: done"
        );
    }

    #[test]
    fn the_d353_receive_descriptor_splits_words_between_the_two_fx_cores() {
        let (mut s, mut ext) = (Sc57x::new(0), Dm::default());
        // FX receive: addr 0x28300830, x 2, xmod 0x800000, y 40, ymod -0x7FFFFC, cfg 0x04064223
        for (k, w) in [
            0x2000_4138u32,
            0x2830_0830,
            0x0406_4223,
            2,
            0x80_0000,
            40,
            (-0x7F_FFFCi32) as u32,
        ]
        .into_iter()
        .enumerate()
        {
            s.write(0x2000_4138 + 4 * k as u32, w, &mut ext);
        }
        s.write(SPORT2A + 0x80, 0x2000_4138, &mut ext); // SPORT2B: next channel
        s.write(SPORT2A + 0x88, 0x0406_4223, &mut ext);
        s.enable_sport_dma();
        s.sports[5].rx.extend((0..80u32).map(|k| 0x500 + k));
        s.sport_clock(&mut ext);
        for y in 0..40u32 {
            assert_eq!(ext.0[&(0xC_020C + y)], 0x500 + 2 * y, "core 1 gets x = 0");
            assert_eq!(
                ext.0[&(0x0A2C_020C + y)],
                0x501 + 2 * y,
                "core 2 through the window"
            );
        }
    }

    #[test]
    fn regular_dma_keeps_reading_the_raw_address_without_the_sport_translation() {
        let (mut s, mut ext) = (Sc57x::new(0), Dm::default());
        ext.0.insert(0x2830_0830, 0x55); // the raw key: what LP1 read before D364
        ext.0.insert(0xC_020C, 0x66); // what the translation would read
        for (a, v) in [
            (0x30FF_F084u32, 0x2830_0830u32),
            (0x30FF_F08C, 1),
            (0x30FF_F088, 0x221),
        ] {
            s.write(a, v, &mut ext);
        }
        s.enable_sport_dma();
        assert_eq!(s.lp1.tx, vec![0x55]);
    }
}
