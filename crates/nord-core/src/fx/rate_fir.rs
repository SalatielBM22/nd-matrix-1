//! The two-channel FIR of the rate matcher ([`super::fw_rate_match`]) over its history ring.
//!
//! Each tap is interpolated between two adjacent rows of a kernel table. The taps run over
//! contiguous slices (the ring is split at its wrap once), so the loop carries no index
//! arithmetic or bounds check. The additions stay in tap order for each channel, so the result is
//! bit for bit that of the indexed loop.

/// `sum of (lo[i] + (hi[i] - lo[i]) * w) * ring[(start + i) % N]` per channel, for every
/// `i < lo.len()`, added in order of `i`. `lo`, `hi` have the same length, at most `N`.
#[inline(always)]
pub(super) fn fir<const N: usize>(
    lo: &[f32],
    hi: &[f32],
    w: f32,
    ring: &[[f32; 2]; N],
    start: usize,
) -> [f32; 2] {
    let start = start % N;
    let first = lo.len().min(N - start);
    let mut acc = [0.0f32; 2];
    let mut run = |lo: &[f32], hi: &[f32], xs: &[[f32; 2]]| {
        for ((&a, &b), x) in lo.iter().zip(hi).zip(xs) {
            let k = a + (b - a) * w;
            acc[0] += k * x[0];
            acc[1] += k * x[1];
        }
    };
    run(&lo[..first], &hi[..first], &ring[start..start + first]);
    run(&lo[first..], &hi[first..], &ring[..lo.len() - first]);
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The loop `fir` replaces.
    fn indexed<const N: usize>(
        lo: &[f32],
        hi: &[f32],
        w: f32,
        ring: &[[f32; 2]; N],
        start: usize,
    ) -> [f32; 2] {
        let mut acc = [0.0f32; 2];
        for i in 0..lo.len() {
            let k = lo[i] + (hi[i] - lo[i]) * w;
            let x = ring[(start + i) % N];
            acc[0] += k * x[0];
            acc[1] += k * x[1];
        }
        acc
    }

    #[test]
    fn equals_the_indexed_loop_bit_for_bit_at_every_wrap_position() {
        let mut s = 0x2545_F491_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            // wide exponent spread, so a changed addition order would show
            f32::from_bits((s & 0x807F_FFFF) | ((100 + (s >> 24) % 50) << 23))
        };
        let mut ring = [[0.0f32; 2]; 64];
        for x in &mut ring {
            *x = [next(), next()];
        }
        for len in [0, 1, 31, 32, 37, 64] {
            let lo: Vec<f32> = (0..len).map(|_| next()).collect();
            let hi: Vec<f32> = (0..len).map(|_| next()).collect();
            for start in 0..130 {
                let w = 0.37;
                let got = fir(&lo, &hi, w, &ring, start).map(f32::to_bits);
                let want = indexed(&lo, &hi, w, &ring, start).map(f32::to_bits);
                assert_eq!(got, want, "len {len}, start {start}");
            }
        }
    }
}
