//! Stored synth knobs of `.ns4p` files as TSV, the knob side of the program recall check
//! (`tools/synth_knob_words.py recall`, `docs/research/synth-knob-words.md`).
//!
//! `cargo run --release -p nord-tools --bin synth_knob_dump -- DIR > knobs.tsv`

use std::path::PathBuf;

use nord_core::cbin::{CbinFile, SynthLayerDecoded};

const HEADER: &str =
    "program\tlayer\tfilter_on\tflt_type\tcutoff_knob\tres_knob\tenv_amt_knob\tosc_type\tcategory\twave\tmorph\tosc_mode";

fn row(program: &str, layer: usize, l: &SynthLayerDecoded) -> Option<String> {
    let raw = l.raw?;
    let cutoff = l.filter_cutoff_knob?;
    Some(format!(
        "{program}\t{layer}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
        u8::from(l.filter_on),
        raw.filter_type,
        cutoff,
        (l.filter_resonance * 127.0).round(),
        (l.filter_env_amount * 127.0).round(),
        l.osc_type,
        l.osc_category,
        l.osc_wave,
        u8::from(!l.filter_cutoff_morph.is_zero()),
        l.osc_mode,
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args()
        .nth(1)
        .ok_or("usage: synth_knob_dump DIR_OF_NS4P")?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.sort();
    println!("{HEADER}");
    for path in files {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let synth = CbinFile::parse(&std::fs::read(&path)?)?.decode_synth_preset()?;
        for (i, l) in [&synth.layer_a, &synth.layer_b, &synth.layer_c]
            .into_iter()
            .enumerate()
        {
            if let Some(line) = row(&name, i, l).filter(|_| l.enabled) {
                println!("{line}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_without_stored_knobs_gives_no_row() {
        assert_eq!(row("x", 0, &SynthLayerDecoded::default()), None);
        assert_eq!(HEADER.split('\t').count(), 12);
    }
}
