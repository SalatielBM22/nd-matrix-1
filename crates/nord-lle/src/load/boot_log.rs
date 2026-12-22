//! The ARM boot's DSP message stream, recorded outside the engine (decision D265,
//! `docs/research/lle4-live-audio.md`): the log parser, the host wrapper that plays it on the first
//! tick and the volume event that unmutes FX Core1.

use crate::arm::{ArmHost, ArmTierStats};
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;

/// `"key": value` of one JSON line without a JSON parser (the capture log is flat, one object per
/// line, string values without escapes).
fn json_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\": ");
    let at = line.find(&pat)? + pat.len();
    let rest = &line[at..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim().trim_matches('"'))
}

fn json_num(line: &str, key: &str) -> Option<u32> {
    let v = json_field(line, key)?;
    match v.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => v.parse().ok(),
    }
}

/// The ARM boot's DSP messages from a capture log (`tools/arm_bulk_tables.py capture --out DIR`
/// writes `DIR/boot_log.jsonl`, one object per message with `phase`, `comm`, `path`, `w1`, `w2`,
/// `pc`). Only phase `boot` is read: the `settle N` phases are the Python harness's own
/// post-boot traffic, which the engine produces itself.
///
/// Why this exists (EMPIRICAL, `docs/research/lle4-live-audio.md`): the Rust `Arm0` installs its
/// fake DSP ports after the boot (`Machine::install_dsp_ports`), so the 80,815 messages the real
/// boot writes to the real EMIFA ports (28,375 PNO core 1, 24,417 ORG, 12,597 PNO core 2, 1,655
/// and 860 FX, 24 SMP, **290 SY**) never reach a chip. Without them the SY chip is addressed by no
/// message at all and the tone chips start from an empty state.
pub fn parse_boot_log(text: &str) -> Vec<Message> {
    text.lines()
        .filter(|l| json_field(l, "phase") == Some("boot"))
        .filter_map(|l| {
            Some(Message {
                path: u8::try_from(json_num(l, "path")?).ok()?,
                comm: u8::try_from(json_num(l, "comm")?).ok()?,
                word1: json_num(l, "w1")?,
                word2: json_num(l, "w2")?,
                pc: json_num(l, "pc").unwrap_or(0),
                age: 0,
            })
        })
        .collect()
}

/// The ARM message of a volume event: the FX Core1 master level word `DM(0xB6518)`
/// `= (v / 127)^2` (the knob taper is 1.0 at its default). VERIFIED: the destination is record 2 of
/// the channel table `0xC0549E28` (`{target 0 = FX core 1, base 0x282D9460}`,
/// `arm-chan-tables.csv`, `tools/arm_params.py records`; `0x28000000 + 4 * 0xB6518 = 0x282D9460`) and the law is
/// `tools/arm_master_level.py` (`0xC01897A4`, `(v * 2^16 * 0x34010204)^2`). The image word is 0
/// (muted) and the boot never writes it (`docs/research/piano-receiver-scale.md` s2), so without
/// a volume event the FX chain outputs exact zero whatever its input is.
pub fn master_volume_message(v: u8) -> Message {
    // the firmware's own arithmetic: int to float of `v << 16`, times the literal, squared
    let x = ((u32::from(v.min(127)) << 16) as f32) * f32::from_bits(0x3401_0204);
    Message {
        path: 2,
        comm: 0,
        word1: 0x2800_0000 + 4 * 0xB_6518,
        word2: (x * x).to_bits(),
        pc: 0xC018_97A4,
        age: 0,
    }
}

/// An [`ArmHost`] that hands the engine a recorded boot message stream on its first
/// `take_messages`, then behaves as `inner`.
pub struct BootLogArm<A: ArmHost> {
    pub inner: A,
    boot: Vec<Message>,
}

impl<A: ArmHost> BootLogArm<A> {
    pub fn new(inner: A, boot: Vec<Message>) -> Self {
        Self { inner, boot }
    }

    /// Messages still waiting for the first `take_messages`.
    pub fn pending(&self) -> usize {
        self.boot.len()
    }
}

impl<A: ArmHost> ArmHost for BootLogArm<A> {
    fn bind_piano(
        &mut self,
        npno: &[u8],
        entry: u32,
        layer: crate::sound_bind::PianoLayer,
        select_arg: u32,
        dsp_ready: bool,
    ) -> Result<String, String> {
        self.inner
            .bind_piano(npno, entry, layer, select_arg, dsp_ready)
    }
    fn tick(&mut self) -> Result<(), String> {
        self.inner.tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        out.append(&mut self.boot);
        self.inner.take_messages(out);
    }
    fn midi(&mut self, bytes: &[u8]) {
        self.inner.midi(bytes);
    }
    fn panel(&mut self, e: PanelEvent) -> bool {
        self.inner.panel(e)
    }
    fn state_hash(&self) -> u64 {
        self.inner.state_hash()
    }
    fn insns(&self) -> u64 {
        self.inner.insns()
    }
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.inner.set_tier(tier)
    }
    fn tier(&self) -> ArmTier {
        self.inner.tier()
    }
    fn tier_stats(&self) -> Option<ArmTierStats> {
        self.inner.tier_stats()
    }
    fn peek32(&mut self, addr: u32) -> Option<u32> {
        self.inner.peek32(addr)
    }
    fn feed_return(&mut self, chip: u32, core: u32, dm: u32, word: u32) -> bool {
        self.inner.feed_return(chip, core, dm, word)
    }
    fn call_count(&mut self, addr: u32, install: bool) -> Option<(u64, [u32; 4])> {
        self.inner.call_count(addr, install)
    }
    fn machine_dbg(&mut self) -> Option<&mut nord_arm::machine::Machine> {
        self.inner.machine_dbg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ChipNode;
    use nord_sharc::runner::audio_bus::BusNode;

    #[test]
    fn the_boot_log_keeps_boot_messages_and_skips_settle_and_malformed_lines() {
        let log = concat!(
            "{\"phase\": \"boot\", \"chip\": \"SY\", \"comm\": 3, \"path\": 1, \"core\": 0, ",
            "\"w1\": \"0x00092406\", \"w2\": \"0x0000002a\", \"dm\": \"0x92406\", \"pc\": \"0xc0062eac\"}\n",
            "{\"phase\": \"settle 1\", \"comm\": 3, \"path\": 1, \"w1\": \"0x1\", \"w2\": \"0x2\", \"pc\": \"0x3\"}\n",
            "{\"phase\": \"boot\", \"comm\": 1, \"path\": 2, \"w1\": \"0x28000010\", \"w2\": \"0x3f800000\", \"pc\": \"0x10\"}\n",
            "{\"phase\": \"boot\", \"comm\": 999, \"path\": 2, \"w1\": \"0x1\", \"w2\": \"0x2\"}\n",
            "not json\n",
        );
        let m = parse_boot_log(log);
        assert_eq!(
            m.len(),
            2,
            "the settle, the out-of-range comm and the junk line are dropped"
        );
        assert_eq!(
            m[0],
            Message {
                path: 1,
                comm: 3,
                word1: 0x92406,
                word2: 0x2a,
                pc: 0xc006_2eac,
                age: 0
            }
        );
        assert_eq!(
            (m[1].path, m[1].comm, m[1].word1, m[1].word2),
            (2, 1, 0x2800_0010, 0x3f80_0000)
        );
        assert!(parse_boot_log("").is_empty());
    }

    #[test]
    fn the_volume_event_writes_the_fx_core1_master_word_with_a_squared_taper() {
        let m = master_volume_message(127);
        assert_eq!((m.path, m.comm, m.word1), (2, 0, 0x282D_9460));
        assert_eq!(f32::from_bits(m.word2), 1.0);
        assert_eq!(f32::from_bits(master_volume_message(0).word2), 0.0);
        // `python tools/arm_master_level.py word V` (the firmware law), bit patterns of the printed floats
        for (v, bits) in [(100, 0x3f1e_b866), (64, 0x3e82_0610), (1, 0x3882_0610)] {
            assert_eq!(master_volume_message(v).word2, bits, "volume {v}");
        }
        assert_eq!(master_volume_message(200).word2, m.word2, "clamped to 127");
        // routes to FX core 1, data word 0xB6518
        assert_eq!(
            crate::route::classify(&m),
            crate::route::Dest::Core {
                comm: 0,
                core: 1,
                word: 0xB_6518,
                value: m.word2
            }
        );
    }

    /// Counts what the router posts to it.
    struct Rec(std::rc::Rc<std::cell::RefCell<Vec<(u32, u32)>>>);
    impl BusNode for Rec {
        fn in_frames(&self) -> usize {
            0
        }
        fn run_pass(&mut self, _: &[[f32; 2]]) -> Result<Vec<[f32; 2]>, String> {
            Ok(vec![[0.0; 2]; 2])
        }
        fn post(&mut self, w1: u32, w2: u32) -> bool {
            self.0.borrow_mut().push((w1, w2));
            true
        }
    }

    /// Why SY was idle (`docs/research/lle4-live-audio.md`): its words come with the boot. With
    /// the boot stream in front of the host, the first tick delivers them to comm 3 / core 0.
    #[test]
    fn a_boot_message_for_comm_3_reaches_the_sy_node_on_the_first_tick() {
        use crate::arm::FakeArm;
        use crate::engine::{LleEngine, Precision};
        let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sy = ChipNode {
            comm: 3,
            core: 0,
            name: "sy".into(),
            node: Box::new(Rec(log.clone())),
        };
        let boot = parse_boot_log(concat!(
            "{\"phase\": \"boot\", \"comm\": 3, \"path\": 1, \"w1\": \"0x92406\", \"w2\": \"0x2a\"}\n",
            "{\"phase\": \"boot\", \"comm\": 3, \"path\": 1, \"w1\": \"0x9219e\", \"w2\": \"0x7\"}\n",
        ));
        let arm = BootLogArm::new(FakeArm::default(), boot);
        let mut e = LleEngine::new(arm, vec![sy], vec![], Precision::Exact).unwrap();
        assert!(log.borrow().is_empty());
        e.step().unwrap();
        assert_eq!(log.borrow().as_slice(), &[(0x92406, 0x2a), (0x9219e, 7)]);
        assert_eq!(e.router.sent.get(&(3, 0)), Some(&2));
        assert_eq!(e.router.counted, 0, "nothing is left without a chip");
        e.step().unwrap();
        assert_eq!(log.borrow().len(), 2, "the boot stream is delivered once");
    }

    #[test]
    fn the_boot_stream_comes_out_once_before_the_inner_messages() {
        use crate::arm::FakeArm;
        let mk = |comm, w| Message {
            path: 1,
            comm,
            word1: w,
            word2: 0,
            pc: 0,
            age: 0,
        };
        let inner = FakeArm {
            script: vec![(0, mk(4, 9))],
            ..Default::default()
        };
        let mut a = BootLogArm::new(inner, vec![mk(3, 1), mk(3, 2)]);
        assert_eq!(a.pending(), 2);
        a.tick().unwrap();
        let mut out = Vec::new();
        a.take_messages(&mut out);
        assert_eq!(
            out.iter().map(|m| (m.comm, m.word1)).collect::<Vec<_>>(),
            [(3, 1), (3, 2), (4, 9)]
        );
        out.clear();
        a.take_messages(&mut out);
        assert!(
            out.is_empty() && a.pending() == 0,
            "boot messages are sent only once"
        );
        a.midi(&[0x90]);
        assert_eq!(a.inner.midi_seen.len(), 1);
        assert!(!a.panel(PanelEvent::Key {
            id: 1,
            pressed: true
        }));
        assert_eq!((a.insns(), a.state_hash()), (1, 0));
    }

    /// The golden matrix switches the ARM tier of the host it built; a wrapper that dropped
    /// `set_tier` would make every non-baseline row fail with "no tier".
    #[test]
    fn the_wrapper_passes_the_tier_through_to_the_inner_host() {
        use crate::arm::FakeArm;
        let mut a = BootLogArm::new(FakeArm::default(), vec![]);
        a.set_tier(ArmTier::Superblock).unwrap();
        assert_eq!(a.tier(), ArmTier::Superblock);
        assert_eq!(a.inner.tier, ArmTier::Superblock);
        assert!(a.tier_stats().is_none(), "the double has no counters");
    }
}
