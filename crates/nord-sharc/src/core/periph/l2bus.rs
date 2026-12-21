//! Bus adapters of the ADSP-2157x DMA channels: the LP1 link-port queues and [`L2Bus`], the memory a
//! channel sees (L2, then the core's data window, with the global `0x28xxxxxx` view of `sport.rs`
//! only when SPORT DMA runs).
use super::dma::Port;
use super::l2::L2;
use super::sport;
use super::Bus;
use std::collections::VecDeque;

/// Word queues of the LP1 link port RX/TX DMA (DMA36).
#[derive(Default)]
pub struct Lp1 {
    pub rx: VecDeque<u32>,
    pub tx: Vec<u32>,
}

impl Port for Lp1 {
    fn rx_pop(&mut self) -> Option<u32> {
        self.rx.pop_front()
    }
    fn tx_push(&mut self, w: u32) {
        self.tx.push(w);
    }
}

pub(super) struct L2Bus<'a> {
    pub(super) l2: &'a mut L2,
    pub(super) ext: &'a mut dyn Bus,
    /// Core that owns the channel, for the global `0x28xxxxxx` byte view (`sport.rs`).
    pub(super) own: usize,
    /// Translate the global `0x28xxxxxx` byte view (SPORT DMA only; off for SPI2 and LP1).
    pub(super) global: bool,
}

impl Bus for L2Bus<'_> {
    fn read32(&mut self, a: u32) -> u32 {
        if L2::contains(a) {
            self.l2.read32(a)
        } else if self.global && sport::GLOBAL.contains(&a) {
            self.ext.read32(sport::global_to_dm(a, self.own))
        } else {
            self.ext.read32(a)
        }
    }
    fn write32(&mut self, a: u32, v: u32) {
        if L2::contains(a) {
            self.l2.write32(a, v);
        } else if self.global && sport::GLOBAL.contains(&a) {
            self.ext.write32(sport::global_to_dm(a, self.own), v);
        } else {
            self.ext.write32(a, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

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

    #[test]
    fn the_global_view_is_translated_only_when_asked_and_l2_is_served_locally() {
        let (mut l2, mut ext) = (L2::default(), Dm::default());
        ext.0.insert(0x2830_0830, 7);
        ext.0.insert(0xC_020C, 9);
        let mut raw = L2Bus {
            l2: &mut l2,
            ext: &mut ext,
            own: 0,
            global: false,
        };
        assert_eq!(raw.read32(0x2830_0830), 7);
        let mut glob = L2Bus {
            l2: &mut l2,
            ext: &mut ext,
            own: 0,
            global: true,
        };
        assert_eq!(glob.read32(0x2830_0830), 9);
        glob.write32(0x2000_0010, 5);
        assert_eq!(glob.read32(0x2000_0010), 5);
        let mut lp = Lp1::default();
        lp.tx_push(3);
        assert_eq!(lp.tx, vec![3]);
        assert_eq!(lp.rx_pop(), None);
    }
}
