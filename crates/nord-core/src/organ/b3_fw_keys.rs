//! Key-down state of the B3 processor `0x121E2B` (model 0): the weight windows and the gain word
//! from the per-footage ARM key-down table.
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.9. Research: `docs/research/b3-stage-fw.md`. The
//! table `b3-fw-keys.csv` is the real ARM key-down of `Edt_Org_kModel = 0` (`tools/organ_bass_state.py
//! capture --model 0`, one run per drawbar at level 8, merged by `tools/organ_b3_fw_keys.py`): for
//! every key 24..=108 and footage, the increments the drawbar item adds to window 1
//! (`DM 0x951F1 + k`) and to the step `S` of the gain word, and the percussion item's window 2
//! (`DM 0x95241 + k`). The state of a set of held keys is their sum in press order, each footage
//! scaled by the drawbar level gain over the level 8 gain (ASSUMED linear, checked by
//! `drawbar_levels_scale_the_footage_increments`).

use super::drawbar::{drawbar_gain_law, DrawbarLaw};

const CSV: &str = include_str!("../../../../docs/research/data/b3-fw-keys.csv");
/// First and last key of the table.
pub(super) const FIRST_KEY: usize = 24;
const KEYS: usize = 85;
/// Words of window 1 and window 2.
pub(super) const W1_WORDS: usize = 56;
pub(super) const W2_WORDS: usize = 68;
const FOOTAGES: usize = 9;

/// Increments of one key: per footage `(window 1 index, delta)` rows and the step of `S`, and the
/// window 2 rows of the percussion item.
#[derive(Debug, Clone, Default)]
struct KeyRows {
    w1: [Vec<(u8, f32)>; FOOTAGES],
    step: [f32; FOOTAGES],
    w2: Vec<(u8, f32)>,
}

/// Held keys, drawbars and the windows they produce.
#[derive(Debug, Clone)]
pub(super) struct B3Keys {
    rows: Vec<KeyRows>,
    drawbars: [u8; FOOTAGES],
    order: [u8; 128],
    len: usize,
    w1: [f32; W1_WORDS],
    w2: [f32; W2_WORDS],
    s: f32,
}

/// `G = phi(S)`: the soft clip of the plain step sum (the Bass law, `b3_bass_state.rs`).
///
/// ASSUMED for the B3: same law as the Bass; checked against the oracle chords of
/// `tests::g_follows_phi_on_the_captured_sequences`.
pub(super) fn phi(s: f32) -> f32 {
    let n = (2.0 * s).floor().max(0.0);
    let p = 2.0_f32.powf(-n);
    1.0 - p + (s - 0.5 * n) * p
}

impl B3Keys {
    /// Parses the table (setup time only).
    pub(super) fn new() -> Self {
        let mut rows = vec![KeyRows::default(); KEYS];
        for line in CSV.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let (Some(key), Some(foot), Some(win), Some(idx)) = (
                f[0].parse::<usize>()
                    .ok()
                    .and_then(|k| k.checked_sub(FIRST_KEY)),
                f[1].parse::<usize>().ok(),
                f[2].parse::<usize>().ok(),
                f[3].parse::<u8>().ok(),
            ) else {
                continue;
            };
            let v = f32::from_bits(u32::from_str_radix(&f[4][2..], 16).unwrap_or(0));
            let Some(r) = rows.get_mut(key) else { continue };
            match win {
                0 => r.step[foot] = v,
                1 => r.w1[foot].push((idx, v)),
                _ => r.w2.push((idx, v)),
            }
        }
        Self {
            rows,
            drawbars: [8; FOOTAGES],
            order: [0; 128],
            len: 0,
            w1: [0.0; W1_WORDS],
            w2: [0.0; W2_WORDS],
            s: 0.0,
        }
    }

    fn holds(&self, key: u8) -> bool {
        self.order[..self.len].contains(&key)
    }

    fn apply(&mut self, key: u8) {
        let Some(r) = usize::from(key)
            .checked_sub(FIRST_KEY)
            .and_then(|k| self.rows.get(k))
        else {
            return;
        };
        for j in 0..FOOTAGES {
            let g = drawbar_gain_law(self.drawbars[j], DrawbarLaw::Firmware);
            if g == 0.0 {
                continue;
            }
            for &(i, d) in &r.w1[j] {
                self.w1[usize::from(i)] += d * g;
            }
            self.s += r.step[j] * g;
        }
        for &(i, d) in &r.w2 {
            self.w2[usize::from(i)] += d;
        }
    }

    fn rebuild(&mut self) {
        let (order, len) = (self.order, self.len);
        self.w1 = [0.0; W1_WORDS];
        self.w2 = [0.0; W2_WORDS];
        self.s = 0.0;
        for &k in &order[..len] {
            self.apply(k);
        }
    }

    /// Key-down in press order (a held key is ignored).
    pub(super) fn key_down(&mut self, key: u8) {
        if key > 127 || self.holds(key) {
            return;
        }
        self.order[self.len] = key;
        self.len += 1;
        self.apply(key);
    }

    /// Key-up: the state is replayed without the key.
    pub(super) fn key_up(&mut self, key: u8) {
        let Some(pos) = self.order[..self.len].iter().position(|&k| k == key) else {
            return;
        };
        self.order.copy_within(pos + 1..self.len, pos);
        self.len -= 1;
        self.rebuild();
    }

    /// New drawbar levels `0..=8`; the held keys are replayed when they changed.
    pub(super) fn set_drawbars(&mut self, d: &[u8; FOOTAGES]) -> bool {
        let changed = *d != self.drawbars;
        if changed {
            self.drawbars = *d;
            self.rebuild();
        }
        changed
    }

    /// `G` (`DM 0xB44C9`).
    pub(super) fn g(&self) -> f32 {
        phi(self.s)
    }

    /// Windows 1 and 2.
    pub(super) fn windows(&self) -> (&[f32; W1_WORDS], &[f32; W2_WORDS]) {
        (&self.w1, &self.w2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(keys: &[u8], d: [u8; 9]) -> B3Keys {
        let mut b = B3Keys::new();
        b.set_drawbars(&d);
        for &k in keys {
            b.key_down(k);
        }
        b
    }

    #[test]
    fn the_table_covers_every_key_and_footage() {
        let b = B3Keys::new();
        assert!(b.rows.iter().filter(|r| !r.w2.is_empty()).count() > 60);
        assert!((0..9).all(|j| b.rows.iter().any(|r| !r.w1[j].is_empty())));
    }

    /// VERIFIED: window words of the captured chord (key-down 60 64 67, drawbars `888000000`,
    /// `b3-fw-chord-delta.csv`): words `0x951FD + ..` and `0x95265 + ..` within f32 rounding.
    #[test]
    fn the_chord_windows_equal_the_captured_words() {
        let b = chord(&[60, 64, 67], [8, 8, 8, 0, 0, 0, 0, 0, 0]);
        let (w1, w2) = b.windows();
        let delta = include_str!("../../../../docs/research/data/b3-fw-chord-delta.csv");
        let mut seen = 0;
        for line in delta.lines().filter(|l| l.starts_with("M,")) {
            let f: Vec<&str> = line.split(',').collect();
            let base = usize::from_str_radix(f[1], 16).unwrap();
            for (k, w) in f[2].split(' ').enumerate() {
                let (a, v) = (
                    base + k,
                    f32::from_bits(u32::from_str_radix(w, 16).unwrap()),
                );
                let got = match a {
                    0x9_51F1..=0x9_5228 => w1[a - 0x9_51F1],
                    0x9_5241..=0x9_5284 => w2[a - 0x9_5241],
                    _ => continue,
                };
                assert!(
                    (got - v).abs() <= 1e-6 * v.abs().max(1e-3),
                    "{a:x}: {got} {v}"
                );
                seen += 1;
            }
        }
        assert_eq!(seen, 11);
    }

    #[test]
    fn key_up_replays_the_remaining_keys_and_silent_footages_add_nothing() {
        let mut b = chord(&[60, 64, 67], [8, 0, 0, 0, 0, 0, 0, 0, 0]);
        let full = *b.windows().0;
        b.key_up(64);
        let rest = chord(&[60, 67], [8, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(b.windows().0, rest.windows().0);
        assert_ne!(full, *b.windows().0);
        let off = chord(&[60], [0; 9]);
        assert!(off.windows().0.iter().all(|&w| w == 0.0));
    }

    #[test]
    fn phi_is_the_identity_below_a_half_and_saturates() {
        assert!((phi(0.3) - 0.3).abs() < 1e-7);
        assert!(phi(10.0) < 1.0 && phi(10.0) > 0.99);
    }
}
