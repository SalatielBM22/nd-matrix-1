//! The effects-off copy of a program file, so the oracle can render the same program dry.

use super::{blocks, make_dry};
use nord_core::cbin::{CbinFile, ProgramDecoded};

/// The effect kinds of a layer block, as `fx_summary` names them.
pub const EFFECT_KINDS: [&str; 6] = ["mod1", "mod2", "amp", "comp", "dly", "rvb"];

/// `bytes` of a `.ns4p` with every effect block and the master compressor off. Only the bits
/// behind those switches change (`ProgramDecoded::to_cbin_file_like`). `Err` when the written
/// file does not decode back dry.
pub fn dry_program_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    only_effects_bytes(bytes, &[])
}

/// Like [`dry_program_bytes`], but each block keeps the effects named in `keep`
/// ([`EFFECT_KINDS`]) that it already had on.
pub fn only_effects_bytes(bytes: &[u8], keep: &[&str]) -> Result<Vec<u8>, String> {
    let file = CbinFile::parse(bytes).map_err(|e| e.to_string())?;
    let mut prog = file.decode_program().map_err(|e| e.to_string())?;
    // the decoder takes name and slot from the file name / header, keep the template's
    let had: Vec<[bool; 6]> = blocks(&mut prog).into_iter().map(|f| switches(f)).collect();
    make_dry(&mut prog);
    for (f, had) in blocks(&mut prog).into_iter().zip(&had) {
        let on = |i: usize| had[i] && keep.contains(&EFFECT_KINDS[i]);
        f.mod1_enabled = on(0);
        f.mod2_enabled = on(1);
        f.amp_enabled = on(2);
        f.comp_enabled = on(3);
        f.delay_enabled = on(4);
        f.reverb_enabled = on(5);
    }
    let out = prog
        .to_cbin_file_like(&file)
        .map_err(|e| e.to_string())?
        .to_bytes();
    let mut back: ProgramDecoded = CbinFile::parse(&out)
        .and_then(|f| f.decode_program())
        .map_err(|e| e.to_string())?;
    let extra = blocks(&mut back)
        .into_iter()
        .any(|f| (0..6).any(|i| switches(f)[i] && !keep.contains(&EFFECT_KINDS[i])));
    if extra || back.global.master_compressor != 0.0 {
        return Err("the program writer did not switch every effect off".into());
    }
    Ok(out)
}

/// The on/off switches of a block in [`EFFECT_KINDS`] order.
fn switches(f: &nord_core::cbin::FxDecoded) -> [bool; 6] {
    [
        f.mod1_enabled,
        f.mod2_enabled,
        f.amp_enabled,
        f.comp_enabled,
        f.delay_enabled,
        f.reverb_enabled,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dry_copy_decodes_dry_and_keeps_the_rest() {
        let mut p = ProgramDecoded::default();
        p.global.tempo_bpm = 97.0;
        p.global.master_compressor = 5.0;
        p.organ.fx.delay_enabled = true;
        p.synth.fx_b.reverb_enabled = true;
        p.synth.fx_b.reverb_type_raw = 3;
        let bytes = p.to_cbin_file(1, 2).unwrap().to_bytes();
        let dry = dry_program_bytes(&bytes).unwrap();
        assert_eq!(dry.len(), bytes.len());
        assert_ne!(dry, bytes);
        let back = CbinFile::parse(&dry).unwrap().decode_program().unwrap();
        assert!(!back.organ.fx.delay_enabled && !back.synth.fx_b.reverb_enabled);
        assert_eq!(back.synth.fx_b.reverb_type_raw, 3);
        assert_eq!(back.global.tempo_bpm, 97.0);
        // already dry: a second pass changes nothing
        assert_eq!(dry_program_bytes(&dry).unwrap(), dry);
    }
}
