//! The FX defaults switches of the shared firmware options (bean ns4-3o4j, D101, D308).
//!
//! `--fx-defaults-firmware` writes the ARM table words into chains that hold no program (a bare
//! engine). Two ablation flags reproduce what the parity audit measured before this split: the
//! flag ran after the program load and overwrote the saved FX amounts of every layer.

use crate::engine::Stage4Engine;

/// Applies the FX default switches to all seven FX chains. `defaults` skips chains that loaded a
/// program; `reset` (all eight words) and `reset7` (without `reverb_mix`) overwrite them too.
pub fn apply_fx_defaults(engine: &mut Stage4Engine, defaults: bool, reset: bool, reset7: bool) {
    for c in engine.fx_chains.iter_mut() {
        if defaults {
            c.apply_firmware_defaults();
        }
        if reset {
            c.reset_to_firmware_defaults(true);
        }
        if reset7 {
            c.reset_to_firmware_defaults(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbin::FxDecoded;

    fn loaded_engine() -> Stage4Engine {
        let mut e = Stage4Engine::new(48_000.0);
        let mut dec = FxDecoded::default();
        dec.mod1_enabled = true;
        dec.mod1_amount = 0.9;
        dec.reverb_enabled = true;
        dec.reverb_amount = 0.8;
        for c in e.fx_chains.iter_mut() {
            Stage4Engine::apply_fx_chain(c, &dec);
        }
        e
    }

    #[test]
    fn defaults_leave_a_loaded_program_alone() {
        let mut e = loaded_engine();
        apply_fx_defaults(&mut e, true, false, false);
        assert_eq!(e.fx_chains[0].mod1_amount, 0.9);
        assert_eq!(e.fx_chains[0].reverb_mix, 0.8);
    }

    #[test]
    fn defaults_still_set_a_bare_engine() {
        let mut e = Stage4Engine::new(48_000.0);
        apply_fx_defaults(&mut e, true, false, false);
        assert!((e.fx_chains[0].reverb_mix - 0.299213).abs() < 1e-5);
    }

    #[test]
    fn reset_overwrites_the_program_and_reset7_keeps_its_reverb() {
        let mut e = loaded_engine();
        apply_fx_defaults(&mut e, false, false, true);
        assert!((e.fx_chains[0].mod1_amount - 0.503937).abs() < 1e-5);
        assert_eq!(e.fx_chains[0].reverb_mix, 0.8);
        apply_fx_defaults(&mut e, false, true, false);
        assert!((e.fx_chains[0].reverb_mix - 0.299213).abs() < 1e-5);
    }
}
