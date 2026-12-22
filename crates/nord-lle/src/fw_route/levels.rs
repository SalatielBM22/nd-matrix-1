//! What the firmware wiring delivered, for the run report.

use super::{plan, sy};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// Row of the FX core 2 output copied into the FX core 1 strip.
pub const FX2_ROW: usize = 3;
/// Row of the SY words of synth core pair 0.
pub const SY_ROW: usize = 4;
/// Row of the SMP words.
pub const SMP_ROW: usize = 7;

/// Peak magnitude of the words delivered: per strip link and FX core, FX core 2 to core 1, the
/// plain SY words per synth core (column 0), and the SMP words per FX core.
#[derive(Clone, Default)]
pub struct Levels(Arc<[[AtomicU32; 2]; SMP_ROW + 1]>);

impl Levels {
    pub(super) fn note(&self, row: usize, core: usize, word: u32) {
        let x = f32::from_bits(word).abs();
        if x.is_finite() {
            // the bit patterns of non-negative floats order like the values
            self.0[row][core].fetch_max(x.to_bits(), Relaxed);
        }
    }

    pub fn peak(&self, row: usize, core: usize) -> f32 {
        f32::from_bits(self.0[row][core].load(Relaxed))
    }
}

/// Lines naming what arrived where, for the run report.
pub fn report(levels: &Levels) -> String {
    let mut s = String::from("firmware routing, peak |word| delivered (fx1 / fx2):\n");
    for (row, (source, ..)) in plan::SOURCES.iter().enumerate() {
        s.push_str(&format!(
            "  {source:<5} block {row}  {:.6} / {:.6}\n",
            levels.peak(row, 0),
            levels.peak(row, 1)
        ));
    }
    s.push_str(&format!(
        "  smp             {:.6} / {:.6}\n",
        levels.peak(SMP_ROW, 0),
        levels.peak(SMP_ROW, 1)
    ));
    s.push_str(&format!(
        "  fx2 -> fx1 strip   {:.6}\n",
        levels.peak(FX2_ROW, 0)
    ));
    for (k, (dest, ..)) in sy::CONSUMERS.iter().enumerate() {
        s.push_str(&format!(
            "  sy -> {dest:<4} voices   {:.6}\n",
            levels.peak(SY_ROW + k, 0)
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_every_source_and_keeps_the_peak_magnitude() {
        let levels = Levels::default();
        for x in [0.25f32, -0.5, f32::NAN] {
            levels.note(2, 1, x.to_bits());
        }
        assert_eq!(levels.peak(2, 1), 0.5);
        assert_eq!(levels.peak(2, 0), 0.0);
        let text = report(&levels);
        for (source, ..) in plan::SOURCES {
            assert!(text.contains(source), "{source}");
        }
        for name in ["0.500000", "smp", "fx2 -> fx1", "sy -> pno2", "sy -> org2"] {
            assert!(text.contains(name), "{name}");
        }
    }
}
