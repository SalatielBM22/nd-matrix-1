//! Switches every per-layer effect of a decoded program off, for wet / dry comparisons.

use nord_core::cbin::{FxDecoded, ProgramDecoded};

/// Every effect block of the program (organ, two piano, three synth).
fn blocks(p: &mut ProgramDecoded) -> [&mut FxDecoded; 6] {
    [
        &mut p.organ.fx,
        &mut p.piano.fx_a,
        &mut p.piano.fx_b,
        &mut p.synth.fx_a,
        &mut p.synth.fx_b,
        &mut p.synth.fx_c,
    ]
}

/// Clears the on switch of Mod 1, Mod 2, amp, compressor, delay and reverb in every block.
pub fn dry(p: &mut ProgramDecoded) {
    for f in blocks(p) {
        f.mod1_enabled = false;
        f.mod2_enabled = false;
        f.amp_enabled = false;
        f.comp_enabled = false;
        f.delay_enabled = false;
        f.reverb_enabled = false;
    }
}

/// `org:amp,rvb syn1:dly ...`: the effects that are on, per block.
pub fn summary(p: &mut ProgramDecoded) -> String {
    let names = ["org", "pno1", "pno2", "syn1", "syn2", "syn3"];
    let mut out = Vec::new();
    for (name, f) in names.iter().zip(blocks(p)) {
        let on: Vec<&str> = [
            ("mod1", f.mod1_enabled),
            ("mod2", f.mod2_enabled),
            ("amp", f.amp_enabled),
            ("comp", f.comp_enabled),
            ("dly", f.delay_enabled),
            ("rvb", f.reverb_enabled),
        ]
        .iter()
        .filter_map(|(n, on)| on.then_some(*n))
        .collect();
        if !on.is_empty() {
            out.push(format!("{name}:{}", on.join(",")));
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_switches_every_block_off() {
        let mut p = ProgramDecoded::default();
        for f in blocks(&mut p) {
            f.mod1_enabled = true;
            f.reverb_enabled = true;
        }
        assert!(summary(&mut p).starts_with("org:mod1,rvb pno1:"));
        dry(&mut p);
        assert_eq!(summary(&mut p), "");
    }
}
