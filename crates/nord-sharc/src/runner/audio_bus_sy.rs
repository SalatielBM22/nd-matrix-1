//! The SY1SY2 and SMP sample chips as sources of the [`AudioBus`](super::audio_bus::AudioBus).
//!
//! These chips have no mailbox pass: a pass is `isrs_per_pass` audio interrupts served by
//! [`SyModel`] (D153), each of which taps one stereo frame (the SMP post-stage ring, or the SY
//! frame buffer, `live_sy.rs`). The node feeds ARM messages into the model's FIFO queue before the
//! pass and returns the tapped frames. Provenance: the model and its taps are those of
//! `sharc-live` (VERIFIED against the oracle runs of `sy-smp-audio.md`); the number of interrupts
//! per bus tick (default 2 = one tick of the 2-frame PNO lane) is ASSUMED.
use super::audio_bus::{BusNode, Frame};
use super::live_sy::SyModel;
use super::msg::Msg;
use crate::core::Core;

/// Auxiliary output port carrying SY frame words 2..3 (synth layer B, `sample-sy-slots.md`).
pub const SY_LAYER_B_PORT: u32 = 1;
/// Auxiliary output port carrying SY frame words 4..5 (synth layer C, `sample-sy-slots.md`).
pub const SY_LAYER_C_PORT: u32 = 2;
/// Auxiliary output port carrying the SMP's whole transmit units of the last pass, 10 word pairs
/// per interrupt (empty unless [`BusNode::set_unit_port`] is on).
pub const SMP_UNIT_PORT: u32 = 3;

/// An SY1SY2 or SMP chip on the bus.
pub struct SyNode {
    pub name: String,
    pub core: Core,
    pub model: SyModel,
    /// FIFO messages: `word1` = FIFO address word, `word2` = value, delivered before pass `pass`.
    pub msgs: Vec<Msg>,
    pub every: u32,
    pub pass: u32,
    next_msg: usize,
    layer_ports: [Vec<Frame>; 2],
    unit_port: Vec<Frame>,
}

impl SyNode {
    pub fn new(name: &str, core: Core, model: SyModel, mut msgs: Vec<Msg>, every: u32) -> Self {
        msgs.sort_by_key(|m| m.pass);
        Self {
            name: name.into(),
            core,
            model,
            msgs,
            every,
            pass: 0,
            next_msg: 0,
            layer_ports: [Vec::new(), Vec::new()],
            unit_port: Vec::new(),
        }
    }
}

impl BusNode for SyNode {
    fn in_frames(&self) -> usize {
        0
    }

    fn every(&self) -> u32 {
        self.every
    }

    fn core_mut(&mut self) -> Option<&mut Core> {
        Some(&mut self.core)
    }

    fn set_pcm_feeds(&mut self, feeds: Vec<crate::runner::pcm_feed::PcmFeed>) -> bool {
        self.model.pcm_feeds = feeds;
        true
    }

    fn set_chain_stream(&mut self, logical_start: u32, words: &[u32]) -> bool {
        use crate::core::periph::epchain::{PAGE_STRIDE, PAGE_TABLE, PAGE_TABLE_LEN};
        self.core.enable_epchain();
        if let Some(ep) = self.core.epchain() {
            ep.load_pages(0x0C00_0000, logical_start, words);
        }
        // identity page table: the physical base of logical page `p` is `p * PAGE_STRIDE`
        for p in 0..PAGE_TABLE_LEN {
            let _ = self.core.dm_write(PAGE_TABLE + p, p * PAGE_STRIDE);
        }
        self.model.staging_refill = false;
        self.model.pcm_feeds.clear();
        true
    }

    fn load_ext(&mut self, base: u32, words: &[u32]) -> bool {
        // `enable_epchain` starts a fresh model: switch it on once, later loads add to it
        if self.core.epchain().is_none() {
            self.core.enable_epchain();
        }
        if let Some(ep) = self.core.epchain() {
            ep.load_words(base, words);
        }
        self.model.staging_refill = false;
        self.model.pcm_feeds.clear();
        true
    }

    fn set_bus_tap(&mut self, tap: crate::runner::live_bus::BusTap) -> bool {
        self.model.bus_tap = Some(tap);
        true
    }

    fn set_service_feed(&mut self, on: bool) -> bool {
        self.model.service_feed = on;
        true
    }

    fn checksum_skipped(&self) -> u64 {
        self.model.checksum_skipped
    }

    fn set_pace_after(&mut self, calls: u64, pace: usize) -> bool {
        self.model =
            std::mem::replace(&mut self.model, SyModel::new(1)).with_pace_after(calls, pace);
        true
    }

    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        while self.next_msg < self.msgs.len() && self.msgs[self.next_msg].pass <= self.pass {
            let m = self.msgs[self.next_msg];
            self.model.send(m.word1, m.word2);
            self.next_msg += 1;
        }
        let (_, ok) = self.model.pass(&mut self.core);
        if let Some(e) = self.model.take_error() {
            return Err(format!("{}: pass {}: {e}", self.name, self.pass));
        }
        if !ok {
            return Err(format!("{}: pass {} failed", self.name, self.pass));
        }
        self.pass += 1;
        for (slot, dst) in self.layer_ports.iter_mut().enumerate() {
            dst.clear();
            if self.model.tap_layers {
                dst.extend(
                    self.model
                        .layer_frames(slot)
                        .iter()
                        .map(|f| [f32::from_bits(f[0]), f32::from_bits(f[1])]),
                );
            }
        }
        self.unit_port.clear();
        self.unit_port.extend(
            self.model
                .unit_pairs()
                .iter()
                .map(|f| [f32::from_bits(f[0]), f32::from_bits(f[1])]),
        );
        Ok(self
            .model
            .frames()
            .iter()
            .map(|f| [f32::from_bits(f[0]), f32::from_bits(f[1])])
            .collect())
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        self.model.send(word1, word2);
        true
    }

    fn port_output(&self, port: u32) -> &[Frame] {
        match port {
            SY_LAYER_B_PORT => &self.layer_ports[0],
            SY_LAYER_C_PORT => &self.layer_ports[1],
            SMP_UNIT_PORT => &self.unit_port,
            _ => &[],
        }
    }

    fn set_unit_port(&mut self, on: bool) -> bool {
        self.model.tap_units = on;
        true
    }

    fn set_isrs_per_pass(&mut self, isrs: u32) -> bool {
        self.model.isrs_per_pass = isrs.max(1);
        true
    }

    fn set_layer_ports(&mut self, on: bool) -> bool {
        self.model.tap_layers = on;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::live_bus::BusTap;
    use super::*;

    /// Core with `RTI` in every vector (IVT at short word `0x120000`, 12 parcels per vector), so an
    /// interrupt costs nothing and the tapped bus pair is whatever the host wrote.
    fn core_with_rti_vectors() -> Core {
        let mut image = vec![0u8; 0x24_0000 + 2 * 12 * 20];
        for v in 0..20usize {
            let at = 0x24_0000 + 2 * 12 * v;
            for (k, p) in [0x0bbeu16, 1, 1].iter().enumerate() {
                image[at + 2 * k..at + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
            }
        }
        let mut c = Core::new(&image);
        c.pc = 0x12_0000 + 3 * 100;
        c.mode1 |= 1 << 12; // MODE1.IRPTEN
        c.write_ureg(0x7D, 1 << 10); // LIRPTL mask bit of vector 17, as the firmware sets it
        c
    }

    fn msg(pass: u32, word1: u32, word2: u32) -> Msg {
        Msg { pass, word1, word2 }
    }

    #[test]
    fn a_pass_returns_one_tapped_frame_per_interrupt_and_messages_follow_pass_order() {
        let mut core = core_with_rti_vectors();
        core.dm_write(0x9_405A, 1.0f32.to_bits()).unwrap();
        core.dm_write(0x9_405B, (-0.5f32).to_bits()).unwrap();
        let mut model = SyModel::new(2);
        model.bus_tap = BusTap::parse(0x9_405A, Some("f")).unwrap();
        // given out of order: the pass-1 message must not enter the queue in pass 0
        let msgs = vec![msg(1, 7, 8), msg(0, 5, 6)];
        let mut n = SyNode::new("sy", core, model, msgs, 1);
        assert_eq!((n.in_frames(), n.every()), (0, 1));
        let f = n.run_pass(&[]).unwrap();
        assert_eq!(
            f,
            vec![[1.0, -0.5], [1.0, -0.5]],
            "isrs_per_pass = 2 frames"
        );
        assert_eq!(
            (n.pass, n.model.queued()),
            (1, 1),
            "only the pass-0 message queued"
        );
        n.run_pass(&[]).unwrap();
        assert_eq!(
            n.model.queued(),
            2,
            "FIFO cap 0: the queue is kept, both messages in"
        );
        assert!(n.core_mut().is_some());
    }

    #[test]
    fn a_node_takes_a_bus_tap_after_it_was_built_and_reads_that_pair() {
        let mut core = core_with_rti_vectors();
        core.dm_write(0x9_404E, 0.25f32.to_bits()).unwrap();
        core.dm_write(0x9_404F, 0.5f32.to_bits()).unwrap();
        let mut n = SyNode::new("smp", core, SyModel::smp(2), vec![], 1);
        let tap = BusTap::parse(0x9_404E, Some("f")).unwrap().unwrap();
        assert!(n.set_bus_tap(tap));
        assert_eq!(n.run_pass(&[]).unwrap()[0], [0.25, 0.5]);
    }

    #[test]
    fn a_node_takes_a_pace_after_it_was_built() {
        let mut n = SyNode::new(
            "smp",
            core_with_rti_vectors(),
            SyModel::smp(2).unpaced(),
            vec![],
            1,
        );
        assert_eq!(n.model.effective_pace(), 0);
        assert!(n.set_pace_after(0, 1));
        assert_eq!(n.model.effective_pace(), 1);
    }

    #[test]
    fn a_posted_message_goes_straight_into_the_model_queue() {
        let mut n = SyNode::new("sy", core_with_rti_vectors(), SyModel::new(2), vec![], 1);
        assert!(n.set_service_feed(true) && n.model.service_feed);
        n.model.checksum_skipped = 3;
        assert_eq!(n.checksum_skipped(), 3);
        assert!(n.post(0x92196, 3));
        assert_eq!(n.model.queued(), 1);
    }

    #[test]
    fn a_chain_stream_loads_the_image_and_switches_the_stand_ins_off() {
        let mut n = SyNode::new("sy", core_with_rti_vectors(), SyModel::new(1), vec![], 1);
        n.model.pcm_feeds = vec![super::super::pcm_feed::PcmFeed::new(0, vec![0.5; 4])];
        assert!(n.model.staging_refill, "the synthetic fill is the default");
        // logical word 0x3FE0 + 5 is page 1, position 5: base 0x4000 + header 0x20 + 5
        assert!(n.set_chain_stream(0x3FE0 + 5, &[7, 8, 9]));
        assert!(!n.model.staging_refill && n.model.pcm_feeds.is_empty());
        let ep = n.core.epchain().expect("chain model on");
        assert_eq!(
            [0, 1, 2].map(|k| ep.read_ext(0x0C00_0000 + 0x4000 + 0x20 + 5 + k)),
            [Some(7), Some(8), Some(9)]
        );
        // the identity page table the ISR adds to the position
        assert_eq!(n.core.dm_read(0xB2000 + 12).unwrap(), 12 * 0x4000);
    }

    #[test]
    fn external_words_load_at_their_address_and_the_page_table_is_left_alone() {
        let mut n = SyNode::new("sy", core_with_rti_vectors(), SyModel::new(1), vec![], 1);
        n.model.pcm_feeds = vec![super::super::pcm_feed::PcmFeed::new(0, vec![0.5; 4])];
        n.core.dm_write(0xB2000 + 3, 0x1234).unwrap();
        assert!(n.load_ext(0x0C00_0000 + 0xC000 + 0x20, &[5, 6]));
        assert!(
            n.load_ext(0x0C00_0000 + 0x10000 + 0x20, &[7]),
            "a second load keeps the first"
        );
        assert!(!n.model.staging_refill && n.model.pcm_feeds.is_empty());
        let ep = n.core.epchain().expect("chain model on");
        assert_eq!(
            [0, 1, 2].map(|k| ep.read_ext(0x0C00_0000 + 0xC020 + k)),
            [Some(5), Some(6), None]
        );
        assert_eq!(ep.read_ext(0x0C00_0000 + 0x10020), Some(7));
        assert_eq!(
            n.core.dm_read(0xB2000 + 3).unwrap(),
            0x1234,
            "no identity table"
        );
    }

    #[test]
    fn an_smp_node_exposes_its_whole_units_only_when_opted_in() {
        let mut core = core_with_rti_vectors();
        core.dm_write(0xB_2000 + 13, 0.5f32.to_bits()).unwrap();
        let mut n = SyNode::new("smp", core, SyModel::smp(2).unpaced(), vec![], 1);
        n.run_pass(&[]).unwrap();
        assert!(n.port_output(SMP_UNIT_PORT).is_empty());
        assert!(n.set_unit_port(true));
        n.run_pass(&[]).unwrap();
        let u = n.port_output(SMP_UNIT_PORT);
        assert_eq!(u.len(), 20, "two interrupts, 10 pairs each");
        assert_eq!((u[6], u[16]), ([0.0, 0.5], [0.0, 0.5]));
    }

    #[test]
    fn sy_node_exposes_layer_b_and_c_ports_only_when_opted_in() {
        let mut core = core_with_rti_vectors();
        core.dm_write(0x9_32CA, 0.1f32.to_bits()).unwrap();
        core.dm_write(0x9_32CA + 1, (-0.1f32).to_bits()).unwrap();
        core.dm_write(0x9_32CA + 2, 0.25f32.to_bits()).unwrap();
        core.dm_write(0x9_32CA + 3, (-0.25f32).to_bits()).unwrap();
        core.dm_write(0x9_32CA + 4, 0.5f32.to_bits()).unwrap();
        core.dm_write(0x9_32CA + 5, (-0.5f32).to_bits()).unwrap();
        let mut n = SyNode::new("sy", core, SyModel::new(2), vec![], 1);
        let a = n.run_pass(&[]).unwrap();
        assert_eq!(a, vec![[0.1, -0.1], [0.1, -0.1]]);
        assert!(n.port_output(SY_LAYER_B_PORT).is_empty());
        assert!(n.port_output(SY_LAYER_C_PORT).is_empty());
        assert!(n.set_layer_ports(true));
        n.run_pass(&[]).unwrap();
        assert_eq!(
            n.port_output(SY_LAYER_B_PORT),
            &[[0.25, -0.25], [0.25, -0.25]]
        );
        assert_eq!(n.port_output(SY_LAYER_C_PORT), &[[0.5, -0.5], [0.5, -0.5]]);
        assert!(n.port_output(99).is_empty());
    }
}
