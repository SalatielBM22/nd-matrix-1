//! Organ edit of `ns4 store-program`: `--drawbars 8,0,0,0,0,0,0,0,0` sets the nine drawbars of
//! Organ layer A (16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'; positions 0 to 8); `--percussion on|off`
//! sets Organ layer A's percussion, `--vibrato on|off` its vibrato flag and `--organ-fx off` disables
//! every Organ effect block (amp/EQ, compressor, delay, Mod1, Mod2, reverb); `--organ-only` keeps
//! only the Organ section in both scenes (`section_enable_i = section_enable_ii = 0b100`, so the
//! decoded scene masks name Organ A alone and the Piano and Synth layers stay silent). Used to
//! make one-drawbar programs for the core-versus-LLE drawbar sweep
//! (`docs/research/core-vs-lle-audio.md`).

use crate::cbin::ProgramDecoded;
use crate::engine::Stage4Engine;

/// Parses nine comma separated drawbar positions, each 0 to 8.
pub fn parse_drawbars(text: &str) -> Result<[u8; 9], String> {
    let v: Vec<u8> = text
        .split(',')
        .map(|t| {
            t.trim()
                .parse::<u8>()
                .map_err(|e| format!("--drawbars: {t:?}: {e}"))
        })
        .collect::<Result<_, _>>()?;
    let a: [u8; 9] = v
        .try_into()
        .map_err(|v: Vec<u8>| format!("--drawbars: expected 9 values, got {}", v.len()))?;
    if a.iter().any(|&d| d > 8) {
        return Err("--drawbars: positions are 0 to 8".into());
    }
    Ok(a)
}

/// Applies `--drawbars` (if given in `args`) to Organ layer A of `engine`.
pub fn apply_organ_edits(engine: &mut Stage4Engine, args: &[String]) -> Result<(), String> {
    if let Some(i) = args.iter().position(|a| a == "--drawbars") {
        let v = args.get(i + 1).ok_or("--drawbars needs a value")?;
        engine.organ_a.drawbars = parse_drawbars(v)?;
    }
    if let Some(i) = args.iter().position(|a| a == "--percussion") {
        match args.get(i + 1).map(String::as_str) {
            Some("off") => engine.organ_a.percussion_enabled = false,
            Some("on") => engine.organ_a.percussion_enabled = true,
            other => return Err(format!("--percussion: expected on or off, got {other:?}")),
        }
    }
    Ok(())
}

/// Applies `--vibrato on|off` (if given) to the stored program: Organ layer A's vibrato/chorus
/// flag (the engine export does not carry it, so it is edited on the decoded program).
pub fn apply_program_organ_edits(prog: &mut ProgramDecoded, args: &[String]) -> Result<(), String> {
    if let Some(i) = args.iter().position(|a| a == "--vibrato") {
        match args.get(i + 1).map(String::as_str) {
            Some("off") => prog.organ.vibrato_on = false,
            Some("on") => prog.organ.vibrato_on = true,
            other => return Err(format!("--vibrato: expected on or off, got {other:?}")),
        }
    }
    if args.iter().any(|a| a == "--organ-only") {
        prog.global.section_enable_i = 0b100;
        prog.global.section_enable_ii = 0b100;
        prog.global.scene_1_mask = 1 << crate::morph::LayerId::OrganA as u8;
        prog.global.scene_2_mask = 1 << crate::morph::LayerId::OrganA as u8;
    }
    if let Some(i) = args.iter().position(|a| a == "--organ-fx") {
        match args.get(i + 1).map(String::as_str) {
            Some("off") => {
                let fx = &mut prog.organ.fx;
                fx.mod1_enabled = false;
                fx.mod2_enabled = false;
                fx.amp_enabled = false;
                fx.comp_enabled = false;
                fx.delay_enabled = false;
                fx.reverb_enabled = false;
            }
            other => return Err(format!("--organ-fx: expected off, got {other:?}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_positions_from_zero_to_eight_are_parsed() {
        assert_eq!(
            parse_drawbars("8,0,0,0,0,0,0,0,3").unwrap(),
            [8, 0, 0, 0, 0, 0, 0, 0, 3]
        );
        for bad in ["8,0", "9,0,0,0,0,0,0,0,0", "a,0,0,0,0,0,0,0,0", ""] {
            assert!(parse_drawbars(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn vibrato_is_edited_on_the_decoded_program() {
        let mut p = ProgramDecoded::default();
        p.organ.vibrato_on = true;
        let off: Vec<String> = ["--vibrato", "off"].map(String::from).into();
        apply_program_organ_edits(&mut p, &off).unwrap();
        assert!(!p.organ.vibrato_on);
        assert!(apply_program_organ_edits(&mut p, &off[..1]).is_err());
        assert!(apply_program_organ_edits(&mut p, &["--vibrato".into(), "x".into()]).is_err());
        let on: Vec<String> = ["--vibrato", "on"].map(String::from).into();
        apply_program_organ_edits(&mut p, &on).unwrap();
        assert!(p.organ.vibrato_on);
        p.organ.fx.reverb_enabled = true;
        p.organ.fx.amp_enabled = true;
        let fx: Vec<String> = ["--organ-fx", "off"].map(String::from).into();
        apply_program_organ_edits(&mut p, &fx).unwrap();
        assert!(!p.organ.fx.reverb_enabled && !p.organ.fx.amp_enabled);
        assert!(apply_program_organ_edits(&mut p, &fx[..1]).is_err());
    }

    #[test]
    fn organ_only_leaves_the_organ_section_in_both_scenes() {
        let mut p = ProgramDecoded::default();
        p.global.section_enable_i = 0b101;
        p.global.section_enable_ii = 0b011;
        p.global.scene_1_mask = 0b0001_0001;
        let none: Vec<String> = ["--vibrato", "on"].map(String::from).into();
        apply_program_organ_edits(&mut p, &none).unwrap();
        assert_eq!(
            (p.global.section_enable_i, p.global.section_enable_ii),
            (0b101, 0b011)
        );
        let only: Vec<String> = ["--organ-only"].map(String::from).into();
        apply_program_organ_edits(&mut p, &only).unwrap();
        assert_eq!(
            (p.global.section_enable_i, p.global.section_enable_ii),
            (0b100, 0b100)
        );
        assert_eq!((p.global.scene_1_mask, p.global.scene_2_mask), (1, 1));
    }

    #[test]
    fn the_edit_reaches_layer_a_and_a_missing_value_is_an_error() {
        let mut e = Stage4Engine::new(48_000.0);
        let args: Vec<String> = ["--drawbars", "0,0,8,0,0,0,0,0,0"].map(String::from).into();
        apply_organ_edits(&mut e, &args).unwrap();
        assert_eq!(e.organ_a.drawbars, [0, 0, 8, 0, 0, 0, 0, 0, 0]);
        assert!(apply_organ_edits(&mut e, &args[..1]).is_err());
        let off: Vec<String> = ["--percussion", "off"].map(String::from).into();
        apply_organ_edits(&mut e, &off).unwrap();
        assert!(!e.organ_a.percussion_enabled);
        assert!(apply_organ_edits(&mut e, &off[..1]).is_err());
        let before = e.organ_a.drawbars;
        apply_organ_edits(&mut e, &[]).unwrap();
        assert_eq!(e.organ_a.drawbars, before);
    }
}
