//! What the B3 processor does to a percussion weight on the way to the output
//! (`--b3-percussion-weights on`).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.4.3. Research:
//! `docs/research/organ-percussion-response.md`. `0x121E2B` does not sum the percussion window
//! like a drawbar window: the partial runs through its own path, with a gain that depends on the
//! ring word, and the dry gain `0xB44C0` does not reach it. So the native partial is
//! `W_perc(key) x R(k) x A'(k)` on the wheel of the harmonic, `k` the ring word, outside the dry
//! dip. `A'` is the ring amplitude the key-down leaves on a wheel the percussion item writes
//! after the drawbar item.

use super::b3_bass_gen::GenWeights;
use super::b3_keys::{fold_wheel, WHEEL_GAIN};
use super::b3_perc_weights::B3PercWeights;
use super::b3_tail::tail_gain;
use super::types::NUM_TONEWHEELS;
use super::OrganLayer;

/// VERIFIED: the line of the percussion window over the line of the drawbar window at the same
/// weight and ring word (dry gain 1, gain word `G = 0`, percussion block normal slow with a full
/// envelope), measured on the bit exact processor `0x121E2B`
/// (`b3_bass_fw::perc_response_oracle`, OS v1.66, max error 2e-3 re-run).
const RESPONSE_CSV: &str = include_str!("../../../../docs/research/data/b3-perc-response.csv");
/// Ring words the percussion weights reach.
const WORDS: usize = 79;

/// Ring word of the partial of `key`: `key - 24`, plus a fifth for the 3rd harmonic.
fn ring_word(key: i32, third: bool) -> Option<usize> {
    let k = key - 24 + if third { 7 } else { 0 };
    usize::try_from(k).ok().filter(|&k| k < WORDS)
}

/// The path gain of every ring word, built at setup time.
#[derive(Debug)]
pub(super) struct PercPath {
    /// `R(k) x A'(k)` per ring word.
    gain: [f32; WORDS],
    /// The same over wheel tables without the processor tail (`--b3-tail off`): the response is
    /// measured relative to the drawbar line, which carries the tail gain.
    untailed: [f32; WORDS],
}

impl PercPath {
    pub(super) fn new() -> Self {
        let mut gain = [0.0f32; WORDS];
        for line in RESPONSE_CSV.lines().skip(1) {
            if let Some((k, r)) = line.split_once(',') {
                if let (Ok(k), Ok(r)) = (k.parse::<usize>(), r.parse::<f32>()) {
                    if let Some(slot) = gain.get_mut(k) {
                        *slot = r;
                    }
                }
            }
        }
        let ring = GenWeights::new();
        let mut untailed = [0.0f32; WORDS];
        for k in 0..WORDS {
            gain[k] *= ring.repeat_ratio(36 + k);
            let hz = 440.0 * 2.0f32.powf((36 + k) as f32 / 12.0 - 69.0 / 12.0);
            untailed[k] = gain[k] * tail_gain(hz);
        }
        Self { gain, untailed }
    }

    /// Path gain of the partial of `key` (the transposed key); 0 outside the window.
    #[inline]
    pub(super) fn gain(&self, key: i32, third: bool, tail: bool) -> f32 {
        let table = if tail { &self.gain } else { &self.untailed };
        ring_word(key, third).map_or(0.0, |k| table[k])
    }
}

impl OrganLayer {
    /// Sum of the firmware partials of the held keys over the wheel bus, envelope and level words
    /// included. It does not take the dry dip (VERIFIED, D465).
    pub(super) fn sum_b3_perc_partial(
        &self,
        table: &B3PercWeights,
        shift: i32,
        bus: &[f32; NUM_TONEWHEELS],
    ) -> f32 {
        let third = self.percussion_third_harmonic;
        let off = if third { 19 } else { 12 };
        let level = self.percussion_level_ratio();
        let mut sum = 0.0;
        for (note, _) in self.held_notes.iter().enumerate().filter(|(_, &h)| h) {
            let key = note as i32 + shift;
            let wheel = fold_wheel(key - 24 + off);
            sum += self.note_gains[note]
                * self.perc_env_for(note)
                * level
                * table.weight(key, third)
                * table.path().gain(key, third, self.b3_tail)
                * WHEEL_GAIN[wheel - 12]
                * bus[wheel];
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_response_table_has_one_row_per_ring_word() {
        let rows: Vec<usize> = RESPONSE_CSV
            .lines()
            .skip(1)
            .map(|l| l.split_once(',').unwrap().0.parse().unwrap())
            .collect();
        assert_eq!(rows, (0..WORDS).collect::<Vec<_>>());
    }

    #[test]
    fn the_gain_follows_the_ring_word_of_the_key_and_harmonic() {
        let p = PercPath::new();
        // key 60 = ring word 36: response 4.265 times the repeat ratio of note 72
        let want = 4.265_41 * (0.294_5 / 0.370_4);
        assert!((p.gain(60, false, true) / want - 1.0).abs() < 2e-3);
        // the 3rd harmonic of a key is the ring word of the key a fifth up
        assert_eq!(p.gain(60, true, true), p.gain(67, false, true));
        // outside the 79 ring words
        for (key, third) in [(23, false), (103, false), (16, true), (96, true)] {
            assert_eq!(p.gain(key, third, true), 0.0, "{key} {third}");
        }
    }

    #[test]
    fn without_the_tail_the_partial_takes_the_tail_gain_of_its_wheel() {
        let p = PercPath::new();
        // key 60, 2nd harmonic: note 72, 523.25 Hz
        let ratio = p.gain(60, false, false) / p.gain(60, false, true);
        assert!((ratio - tail_gain(523.251_1)).abs() < 1e-4, "{ratio}");
    }

    /// The whole weight path with the drawbars silent: only the partial sounds, without the dry
    /// dip and at the firmware level words.
    #[test]
    fn the_partial_skips_the_dry_dip_and_follows_the_level_words() {
        let partial = |fast: bool, soft: bool| {
            let mut o = OrganLayer::new(48_000.0);
            o.percussion_enabled = true;
            o.percussion_fast_decay = fast;
            o.percussion_soft = soft;
            o.drawbars = [0; 9];
            let table = B3PercWeights::new(&[100; 256]);
            o.b3_weights
                .set_perc_weights(Some(std::sync::Arc::new(table)));
            o.note_on(60);
            o.percussion_env = 1.0;
            let mut bus = [0.0f32; NUM_TONEWHEELS];
            bus[48] = 1.0; // the wheel of note 72
            for _ in 0..200 {
                o.sum_b3_weights(&bus);
            }
            (o.sum_b3_weights(&bus), o.level_law().bus_gain())
        };
        let (got, bus_gain) = partial(false, false);
        let weight = 100.0 * 127.0 / 524_288.0;
        let want = bus_gain * weight * PercPath::new().gain(60, false, true) * WHEEL_GAIN[36];
        assert!((got / want - 1.0).abs() < 1e-5, "{got} {want}");
        for ((fast, soft), ratio) in [
            ((true, false), 1.45),
            ((false, true), 0.3337),
            ((true, true), 0.4838),
        ] {
            let got = partial(fast, soft).0 / got;
            assert!((got - ratio).abs() < 2e-4, "{fast} {soft} {got}");
        }
    }
}
