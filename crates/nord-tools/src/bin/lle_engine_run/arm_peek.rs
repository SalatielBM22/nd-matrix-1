//! `--arm-peek ADDR[>OFF...][:COUNT]` of `lle_engine_run`: reads ARM words after the run.
//!
//! `ADDR` is the first address; every `>OFF` replaces it by `read32(address) + OFF` (a pointer
//! chain, so `0xC055B144>0>0x288` is `[[0xC055B144]] + 0x288`); `COUNT` (default 1) words are
//! printed from the final address. Diagnostic only: it reads ARM RAM once, at the end of the run,
//! and never writes (`ArmHost::peek32`). Used to compare the layer and zone state the recall left
//! for two programs (`docs/research/lle-synth-voice-path.md`).

use nord_lle::arm::ArmHost;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub struct Peek {
    pub spec: String,
    pub start: u32,
    pub chain: Vec<u32>,
    pub count: u32,
}

fn num(s: &str) -> Result<u32, String> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16),
        None => s.parse(),
    }
    .map_err(|e| format!("--arm-peek {s:?}: {e}"))
}

pub fn parse(spec: &str) -> Result<Peek, String> {
    let (path, count) = match spec.split_once(':') {
        Some((p, c)) => (p, num(c)?),
        None => (spec, 1),
    };
    if count == 0 || count > 1024 {
        return Err(format!("--arm-peek {spec:?}: COUNT is 1..=1024"));
    }
    let mut parts = path.split('>');
    let start = num(parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("--arm-peek {spec:?}: expected ADDR[>OFF...][:COUNT]"))?)?;
    let chain = parts.map(num).collect::<Result<Vec<_>, _>>()?;
    Ok(Peek {
        spec: spec.to_string(),
        start,
        chain,
        count,
    })
}

impl Peek {
    /// Final address after the pointer chain (`None` when the host cannot read memory).
    pub fn address(&self, arm: &mut dyn ArmHost) -> Option<u32> {
        let mut a = self.start;
        for off in &self.chain {
            a = arm.peek32(a)?.wrapping_add(*off);
        }
        Some(a)
    }

    pub fn line(&self, arm: &mut dyn ArmHost) -> String {
        let Some(a) = self.address(arm).filter(|&a| arm.peek32(a).is_some()) else {
            return format!("arm-peek {}: this ARM host has no memory", self.spec);
        };
        let mut s = format!("arm-peek {} = {a:#010x}:", self.spec);
        for k in 0..self.count {
            match arm.peek32(a.wrapping_add(4 * k)) {
                Some(w) => {
                    let _ = write!(s, " {w:08x}");
                }
                None => s.push_str(" ?"),
            }
        }
        s
    }
}

/// `--arm-count ADDR`: installs the call counter before the run (`install`) or formats it after.
pub fn count_line(arm: &mut dyn ArmHost, addr: u32, install: bool) -> String {
    match arm.call_count(addr, install) {
        Some((n, a)) => format!(
            "arm-count {addr:#010x}: {n} calls, last r0..r3 {:08x} {:08x} {:08x} {:08x}",
            a[0], a[1], a[2], a[3]
        ),
        None => format!("arm-count {addr:#010x}: not installed (no machine, or a hook that cannot count is already there)"),
    }
}

/// Distinct `(chip, address, count, known, caller)` of the logged SPI reads with their counts,
/// at most 40 lines, most frequent first.
pub fn return_log_text(r: &nord_arm::machine::dsp_return::DspReturn) -> String {
    let mut m = std::collections::BTreeMap::<(u32, u32, u32, bool, u32), u64>::new();
    for x in &r.log {
        *m.entry((x.chip, x.address, x.count, x.known, x.lr))
            .or_default() += 1;
    }
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    let mut s = format!(
        "return-log: {} reads logged of {} (distinct {})\n",
        r.log.len(),
        r.reads,
        v.len()
    );
    for ((chip, addr, count, known, lr), n) in v.into_iter().take(40) {
        let _ = writeln!(
            s,
            "  chip {chip} addr {addr:#010x} n {count} known {known} lr {lr:#x} x{n}"
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_lle::arm::FakeArm;

    /// A host whose memory is a function of the address.
    struct Mem;
    impl ArmHost for Mem {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, _out: &mut Vec<nord_arm::machine::system::Message>) {}
        fn midi(&mut self, _bytes: &[u8]) {}
        fn peek32(&mut self, addr: u32) -> Option<u32> {
            Some(match addr {
                0x100 => 0x200,
                0x200 => 0x300,
                a => a ^ 0xFF,
            })
        }
    }

    #[test]
    fn a_spec_parses_with_a_chain_and_a_count_and_rejects_bad_ones() {
        let p = parse("0x100>0>0x288:4").unwrap();
        assert_eq!(
            (p.start, p.chain.clone(), p.count),
            (0x100, vec![0, 0x288], 4)
        );
        assert_eq!(parse("16").unwrap().count, 1);
        for bad in ["", ">1", "0x1>x", "0x1:0", "0x1:2000", "zz"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_chain_reads_a_pointer_then_adds_the_offset() {
        let p = parse("0x100>0>0x288").unwrap();
        // [0x100] = 0x200, +0 -> 0x200; [0x200] = 0x300, + 0x288 -> 0x588
        assert_eq!(p.address(&mut Mem), Some(0x588));
        let l = parse("0x100>0:2").unwrap().line(&mut Mem);
        assert_eq!(l, "arm-peek 0x100>0:2 = 0x00000200: 00000300 000002fb");
    }

    #[test]
    fn the_return_log_groups_reads_and_counts_them() {
        use nord_arm::machine::dsp_return::{DspReturn, ReadRec};
        let rec = |address| ReadRec {
            chip: 1,
            address,
            count: 1,
            known: false,
            lr: 0xC000_0010,
        };
        let mut r = DspReturn::default();
        r.log = vec![rec(8), rec(8), rec(12)];
        r.reads = 3;
        let t = return_log_text(&r);
        assert!(t.contains("3 reads logged of 3 (distinct 2)"), "{t}");
        assert!(
            t.contains("addr 0x00000008 n 1 known false lr 0xc0000010 x2"),
            "{t}"
        );
    }

    #[test]
    fn a_host_without_a_machine_says_so_for_the_call_counter() {
        assert!(count_line(&mut FakeArm::default(), 0x100, false).contains("not installed"));
    }

    #[test]
    fn a_host_without_memory_says_so() {
        assert!(parse("0x100")
            .unwrap()
            .line(&mut FakeArm::default())
            .contains("no memory"));
    }
}
