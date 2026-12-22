//! The engine's default wiring (`load::default_routes`) is pinned on synthetic chips, so an opt-in
//! such as `--fx-routing firmware` (D482) cannot change it unnoticed. No firmware data is needed.

use nord_lle::arm::FakeArm;
use nord_lle::engine::{ChipNode, LleEngine, Precision};
use nord_lle::load::default_routes;
use nord_sharc::runner::audio_bus::{BusNode, Frame};

/// A chip that plays a ramp of its own plus whatever its input and ports received.
struct Echo {
    inputs: usize,
    gain: f32,
    pass: u32,
}

impl BusNode for Echo {
    fn in_frames(&self) -> usize {
        self.inputs
    }
    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        self.run_pass_with_ports(input, &[])
    }
    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        self.pass += 1;
        Ok((0..4)
            .map(|i| {
                let own = self.gain * (self.pass * 4 + i as u32) as f32;
                let mut f = [own, -own];
                for src in std::iter::once(input).chain(ports.iter().map(|p| p.1)) {
                    if let Some(x) = src.get(i) {
                        f = [f[0] + 0.5 * x[0], f[1] + 0.5 * x[1]];
                    }
                }
                f
            })
            .collect())
    }
}

/// FNV-1a over the host samples after 32 ticks of the default wiring.
fn default_host_hash() -> (u64, usize) {
    let chips: Vec<ChipNode> = ["pno1", "pno2", "org1", "sy", "smp", "fx1", "fx2"]
        .iter()
        .enumerate()
        .map(|(i, n)| ChipNode {
            comm: i as u8,
            core: 0,
            name: (*n).into(),
            node: Box::new(Echo {
                inputs: if n.starts_with("fx") { 4 } else { 0 },
                gain: 1.0 / (64 << i) as f32,
                pass: 0,
            }),
        })
        .collect();
    let routes = default_routes(&chips);
    let mut e = LleEngine::new(FakeArm::default(), chips, routes, Precision::Exact).unwrap();
    for _ in 0..32 {
        e.step().unwrap();
    }
    let host = e.host();
    let hash = host
        .left
        .iter()
        .chain(&host.right)
        .flat_map(|x| x.to_bits().to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    (hash, host.left.len())
}

#[test]
fn the_default_wiring_gives_the_pinned_host_samples() {
    let (hash, frames) = default_host_hash();
    assert!(frames > 0);
    assert_eq!(
        hash, PINNED,
        "default routing changed: {hash:#018x} over {frames} frames"
    );
}

/// VERIFIED: the value of this test run on `origin/main` without `fw_route` (commit `4b834b7`).
const PINNED: u64 = 0x9f9c_1bec_3368_7405;
