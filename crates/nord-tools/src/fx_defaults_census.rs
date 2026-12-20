//! Census of the saved program FX words against the firmware default words (bean ns4-3o4j).
//!
//! For each factory program the engine loads the program, then each FX chain that took a program
//! block is compared word by word with `LayerFxChain::default_words` of a chain reset to the ARM
//! table (`apply_firmware_defaults`). Numbers only: no firmware or sample content.

use nord_core::cbin::ProgramDecoded;
use nord_core::engine::Stage4Engine;
use nord_core::fx::LayerFxChain;

/// Per word: chains that differ from the firmware word, and of those the chains whose saved value
/// is zero (a disabled effect, the loader writes 0), over all chains of all programs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordCount {
    pub word: String,
    pub chains: usize,
    pub differ: usize,
    pub differ_nonzero: usize,
}

/// Adds the loaded chains of `prog` to `counts` (one entry per table word, created on first use).
pub fn add_program(counts: &mut Vec<WordCount>, prog: &ProgramDecoded) {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(prog);
    let mut reference = LayerFxChain::new(48_000.0);
    reference.reset_to_firmware_defaults(true);
    let fw = reference.default_words();
    if counts.is_empty() {
        *counts = fw
            .iter()
            .map(|(w, _)| WordCount {
                word: (*w).to_string(),
                ..WordCount::default()
            })
            .collect();
    }
    for c in e.fx_chains.iter_mut().filter(|c| c.program_loaded) {
        for ((_, saved), ((_, want), n)) in c
            .default_words()
            .into_iter()
            .zip(fw.iter().zip(counts.iter_mut()))
        {
            n.chains += 1;
            if (saved - want).abs() > 1e-4 {
                n.differ += 1;
                n.differ_nonzero += usize::from(saved != 0.0);
            }
        }
    }
}

/// The CSV of a census (`word,chains,differ,differ_nonzero`).
pub fn to_csv(counts: &[WordCount]) -> String {
    let mut text = String::from("word,chains,differ,differ_nonzero\n");
    for n in counts {
        text.push_str(&format!(
            "{},{},{},{}\n",
            n.word, n.chains, n.differ, n.differ_nonzero
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_program_loads_chains_and_counts_every_table_word() {
        let mut counts = Vec::new();
        add_program(&mut counts, &ProgramDecoded::default());
        assert_eq!(counts.len(), 8);
        assert!(counts.iter().all(|n| n.chains > 0 && n.differ <= n.chains));
        assert!(counts.iter().all(|n| n.differ_nonzero <= n.differ));
    }

    #[test]
    fn csv_has_a_header_and_one_row_per_word() {
        let mut counts = Vec::new();
        add_program(&mut counts, &ProgramDecoded::default());
        let csv = to_csv(&counts);
        assert!(csv.starts_with("word,chains,differ,differ_nonzero\n"));
        assert_eq!(csv.lines().count(), 9);
    }
}
