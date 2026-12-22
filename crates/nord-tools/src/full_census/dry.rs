//! The effects-off copy of a program file, so the oracle can render the same program dry.

use super::{blocks, make_dry};
use nord_core::cbin::{CbinFile, ProgramDecoded};

/// `bytes` of a `.ns4p` with every effect block and the master compressor off. Only the bits
/// behind those switches change (`ProgramDecoded::to_cbin_file_like`). `Err` when the written
/// file does not decode back dry.
pub fn dry_program_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let file = CbinFile::parse(bytes).map_err(|e| e.to_string())?;
    let mut prog = file.decode_program().map_err(|e| e.to_string())?;
    // the decoder takes name and slot from the file name / header, keep the template's
    make_dry(&mut prog);
    let out = prog
        .to_cbin_file_like(&file)
        .map_err(|e| e.to_string())?
        .to_bytes();
    let mut back: ProgramDecoded = CbinFile::parse(&out)
        .and_then(|f| f.decode_program())
        .map_err(|e| e.to_string())?;
    let on = blocks(&mut back).iter().any(|f| {
        f.mod1_enabled
            || f.mod2_enabled
            || f.amp_enabled
            || f.comp_enabled
            || f.delay_enabled
            || f.reverb_enabled
    });
    if on || back.global.master_compressor != 0.0 {
        return Err("the program writer did not switch every effect off".into());
    }
    Ok(out)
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
