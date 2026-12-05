use nord_core::fx::{FwLeslie, FwLeslieE40, RingAdvance};
use std::time::Instant;
fn run<F: FnMut([f32; 4]) -> [f32; 4]>(mut f: F, n: usize) -> (f64, u64) {
    let mut h = 0xcbf29ce484222325u64;
    let t = Instant::now();
    for k in 0..n {
        let x = 0.2 * (k as f32 * 0.0123).sin();
        let o = f([x, 0.7 * x, 0.9 * x, 0.3 * x]);
        for v in o { h = (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3); }
    }
    (t.elapsed().as_secs_f64() * 1e9 / n as f64, h)
}
#[test]
fn bench() {
    for ring in [RingAdvance::ADVANCE, RingAdvance::PASS_RESET8, RingAdvance::FROZEN] {
        let mut a = FwLeslie::with_ring(ring);
        let (ns, h) = run(|io| a.process_block(io), 20000);
        println!("f32  ring {:?}: {:.0} ns/call hash {:016x}", ring, ns, h);
    }
    let mut b = FwLeslieE40::new();
    let (ns, h) = run(|io| b.process_block(io), 5000);
    println!("e40: {:.0} ns/call hash {:016x}", ns, h);
}
