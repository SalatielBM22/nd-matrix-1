//! The synthetic world: no firmware. Three hand-written chips (`pno1`, `org2` tone chips, `fx1`
//! FX-like chip, `tier_fixtures`) behind [`EchoArm`], a scripted ARM that turns MIDI notes into
//! DM word writes on the tone chips. It is what the harness logic is tested on everywhere, and
//! what the plugin's offline-versus-live test drives. It proves the harness, not the firmware.

use super::scenario::Scenario;
use super::world::{fingerprint, Built, World};
use crate::arm::ArmHost;
use crate::engine::ChipNode;
use crate::node::TierNode;
use crate::tier_chips::TieredChips;
use crate::tier_fixtures::{fx_node, tone_node, IN_BASE};
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_sharc::runner::audio_bus::{BusNode, Dest, Route};

/// `(name, comm, core, is FX)` of the synthetic chips, in bus order.
const CHIPS: [(&str, u8, u8, bool); 3] = [
    ("pno1", 1, 1, false),
    ("org2", 2, 2, false),
    ("fx1", 0, 1, true),
];

/// Words written per note, and the DM window base of core 1 and core 2 of comm 1 and 2.
const WORDS: u32 = 4;
const BASES: [(u8, u32); 2] = [(1, 0x2800_0000), (2, 0x2880_0000)];

/// A scripted ARM: a note on writes four words (scaled by note and velocity) into the input
/// buffer of every tone chip on the next tick, a note off writes zeros. Deterministic.
#[derive(Default)]
pub struct EchoArm {
    ticks: u64,
    pending: Vec<Message>,
    held: u32,
    seen: u64,
    tier: ArmTier,
}

impl EchoArm {
    fn write_words(&mut self, scale: f32) {
        for (comm, base) in BASES {
            for k in 0..WORDS {
                let v = scale * (k + 1) as f32 / WORDS as f32;
                self.pending.push(Message {
                    path: 2,
                    comm,
                    word1: base + 4 * (IN_BASE + k),
                    word2: v.to_bits(),
                    pc: 0,
                    age: 0,
                });
            }
        }
    }
}

impl ArmHost for EchoArm {
    fn tick(&mut self) -> Result<(), String> {
        self.ticks += 1;
        Ok(())
    }

    fn take_messages(&mut self, out: &mut Vec<Message>) {
        out.append(&mut self.pending);
    }

    fn midi(&mut self, bytes: &[u8]) {
        if let [status, note, vel] = *bytes {
            self.seen = self
                .seen
                .wrapping_mul(31)
                .wrapping_add(u64::from(status) << 16 | u64::from(note) << 8 | u64::from(vel));
            match (status & 0xF0, vel) {
                (0x90, v) if v > 0 => {
                    self.held += 1;
                    self.write_words(f32::from(note) / 128.0 * f32::from(v) / 127.0);
                }
                (0x80 | 0x90, _) => {
                    self.held = self.held.saturating_sub(1);
                    self.write_words(0.0);
                }
                _ => {}
            }
        }
    }

    fn state_hash(&self) -> u64 {
        self.seen ^ u64::from(self.held) << 40 ^ self.ticks
    }

    fn insns(&self) -> u64 {
        self.ticks
    }

    /// Accepts every tier and behaves the same, like `FakeArm`: the double has no tiers.
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.tier = tier;
        Ok(())
    }

    fn tier(&self) -> ArmTier {
        self.tier
    }
}

/// The synthetic world; stateless.
#[derive(Clone, Copy, Debug, Default)]
pub struct SynthWorld;

fn loaded(sc: &Scenario) -> Vec<(&'static str, u8, u8, bool)> {
    CHIPS.iter().copied().filter(|c| sc.loads(c.0)).collect()
}

fn routes(chips: &[(&str, u8, u8, bool)]) -> Vec<Route> {
    let fx = chips.iter().position(|c| c.3);
    let dest = fx.map_or(Dest::Host, Dest::Node);
    let mut r: Vec<Route> = chips
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.3)
        .map(|(i, _)| Route {
            from: i,
            to: dest,
            gain: if fx.is_some() { 0.5 } else { 1.0 },
        })
        .collect();
    if let Some(f) = fx {
        r.push(Route {
            from: f,
            to: Dest::Host,
            gain: 1.0,
        });
    }
    r
}

impl World for SynthWorld {
    fn label(&self) -> String {
        "synthetic".into()
    }

    fn fingerprint(&self, sc: &Scenario) -> u64 {
        let names: Vec<&[u8]> = loaded(sc).iter().map(|c| c.0.as_bytes()).collect();
        fingerprint(names)
    }

    fn build(&self, sc: &Scenario) -> Result<Built, String> {
        let chips = loaded(sc);
        let mut nodes = Vec::new();
        let mut handles = Vec::new();
        for (name, comm, core, is_fx) in &chips {
            let core_node = if *is_fx {
                fx_node(name)
            } else {
                tone_node(name)
            };
            let (n, h) = TierNode::pass(core_node);
            nodes.push(ChipNode {
                comm: *comm,
                core: *core,
                name: (*name).into(),
                node: Box::new(n) as Box<dyn BusNode>,
            });
            handles.push(h);
        }
        Ok(Built {
            arm: Box::<EchoArm>::default(),
            routes: routes(&chips),
            chips: TieredChips {
                chips: nodes,
                handles,
            },
        })
    }

    fn send_nodes(&self, sc: &Scenario) -> Result<Vec<Box<dyn BusNode + Send>>, String> {
        Ok(loaded(sc)
            .iter()
            .map(|(name, _, _, is_fx)| {
                let n = if *is_fx {
                    fx_node(name)
                } else {
                    tone_node(name)
                };
                Box::new(n) as Box<dyn BusNode + Send>
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::scenario::find;

    #[test]
    fn a_note_on_becomes_words_for_both_tone_chips_and_a_note_off_zeros() {
        let mut a = EchoArm::default();
        a.midi(&[0x90, 64, 127]);
        let mut m = Vec::new();
        a.take_messages(&mut m);
        assert_eq!(m.len(), 8);
        assert!(m
            .iter()
            .all(|x| x.path == 2 && f32::from_bits(x.word2) > 0.0));
        assert_eq!((m[0].comm, m[4].comm), (1, 2));
        let h = a.state_hash();
        a.midi(&[0x90, 64, 0]);
        a.take_messages(&mut m);
        assert!(m[8..].iter().all(|x| f32::from_bits(x.word2) == 0.0));
        assert_ne!(a.state_hash(), h, "the state records what was played");
        a.midi(&[0xB0, 1]); // not a three byte channel message of ours: ignored
        a.tick().unwrap();
        assert_eq!(a.insns(), 1);
    }

    #[test]
    fn chip_subsets_and_routes_follow_the_scenario() {
        let all = loaded(find("idle").unwrap());
        assert_eq!(all.len(), 3);
        let r = routes(&all);
        assert_eq!(r.len(), 3);
        assert_eq!(
            r[2],
            Route {
                from: 2,
                to: Dest::Host,
                gain: 1.0
            }
        );
        let org = loaded(find("org-key").unwrap());
        assert_eq!(org.iter().map(|c| c.0).collect::<Vec<_>>(), ["org2", "fx1"]);
        let no_fx = loaded(&Scenario {
            chips: &["pno1"],
            ..*find("idle").unwrap()
        });
        assert_eq!(routes(&no_fx)[0].to, Dest::Host);
        let w = SynthWorld;
        assert_eq!(w.send_nodes(find("pno-key").unwrap()).unwrap().len(), 2);
        assert_ne!(
            w.fingerprint(find("pno-key").unwrap()),
            w.fingerprint(find("org-key").unwrap())
        );
        assert_eq!(w.label(), "synthetic");
    }
}
