//! Deterministic digest of a bus run: FNV-1a 64 over the host buffer, the underrun counters and the
//! level statistics of every node. Works on the fields both [`AudioBus`](super::super::audio_bus::AudioBus)
//! and [`ThreadedBus`](super::ThreadedBus) expose, so the two are compared with one number. No wall
//! time, no thread id and no node timing enters it.
use crate::runner::audio_bus::{Level, NodeLevels, Stereo};

/// VERIFIED: FNV-1a 64-bit offset basis of the published FNV reference (Fowler, Noll, Vo), checked
/// by test `fnv_matches_the_published_reference_vectors` (inputs "", "a", "foobar"), exact.
const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// VERIFIED: FNV 64-bit prime 2^40 + 2^8 + 0xb3, same reference and test as [`BASIS`], exact.
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a accumulator.
struct Fnv(u64);

impl Fnv {
    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 = (self.0 ^ u64::from(*x)).wrapping_mul(PRIME);
        }
    }

    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }

    fn level(&mut self, l: &Level) {
        self.u64(u64::from(l.peak.to_bits()));
        self.u64(l.rms().to_bits());
        self.u64(l.samples);
        self.u64(l.non_finite);
        self.u64(l.first_nonzero_tick.unwrap_or(u64::MAX));
    }
}

/// The digest of a run: `host` sample bit patterns, `underruns`, and the input and output level of
/// every node.
pub fn digest(host: &Stereo, underruns: &[u64], levels: &[NodeLevels]) -> u64 {
    let mut h = Fnv(BASIS);
    h.u64(host.left.len() as u64);
    for x in host.left.iter().chain(&host.right) {
        h.bytes(&x.to_bits().to_le_bytes());
    }
    h.u64(underruns.len() as u64);
    for u in underruns {
        h.u64(*u);
    }
    for l in levels {
        h.level(&l.input);
        h.level(&l.output);
    }
    h.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(l: &[f32], r: &[f32]) -> Stereo {
        Stereo {
            left: l.to_vec(),
            right: r.to_vec(),
        }
    }

    #[test]
    fn fnv_matches_the_published_reference_vectors() {
        let h = |s: &str| {
            let mut f = Fnv(BASIS);
            f.bytes(s.as_bytes());
            f.0
        };
        assert_eq!(h(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(h("a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(h("foobar"), 0x8594_4171_f739_67e8);
        assert_eq!(PRIME, (1 << 40) + (1 << 8) + 0xb3);
    }

    #[test]
    fn the_digest_sees_every_sample_bit_the_counters_and_the_levels() {
        let base = digest(&host(&[1.0, 2.0], &[3.0, 4.0]), &[0, 1], &[]);
        assert_eq!(base, digest(&host(&[1.0, 2.0], &[3.0, 4.0]), &[0, 1], &[]));
        assert_ne!(base, digest(&host(&[1.0, 2.0], &[3.0, 4.5]), &[0, 1], &[]));
        assert_ne!(base, digest(&host(&[1.0, 2.0], &[4.0, 3.0]), &[0, 1], &[]));
        assert_ne!(base, digest(&host(&[1.0, 2.0], &[3.0, 4.0]), &[0, 2], &[]));
        // -0.0 and 0.0 differ in bits, and so in the digest
        assert_ne!(
            digest(&host(&[0.0], &[0.0]), &[], &[]),
            digest(&host(&[-0.0], &[0.0]), &[], &[])
        );
        let mut lv = NodeLevels::default();
        let plain = digest(&host(&[], &[]), &[], &[lv]);
        lv.output.add(&[[0.5, 0.25]], 3);
        assert_ne!(plain, digest(&host(&[], &[]), &[], &[lv]));
    }
}
