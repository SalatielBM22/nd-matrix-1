//! Program Transpose on load (OQ64): applied by default; `--legacy-program-transpose` opts out.

use super::Stage4Engine;
use crate::cbin::ProgramDecoded;
use crate::render_opts::FirmwareOptions;

fn program(enabled: bool, value: i8) -> ProgramDecoded {
    let mut p = ProgramDecoded::default();
    p.global.transpose_enabled = enabled;
    p.global.transpose = value;
    p
}

#[test]
fn default_load_applies_the_stored_transpose_and_the_opt_out_ignores_it() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(true, 5));
    assert_eq!(e.effective_transpose(), 5);
    for flag in ["--legacy-program-transpose", "--legacy-all"] {
        let off = FirmwareOptions::from_args(&[flag.to_string()]).unwrap();
        off.apply_to(&mut e);
        assert_eq!(e.effective_transpose(), 0, "{flag}");
    }
}

#[test]
fn it_applies_on_top_of_the_panel_value_in_either_order() {
    let on = FirmwareOptions::from_args(&["--firmware-program-transpose".to_string()]).unwrap();
    let mut e = Stage4Engine::new(48_000.0);
    on.apply_to(&mut e);
    e.apply_program(&program(true, -4));
    assert_eq!(e.effective_transpose(), -4);
    e.set_transpose(1);
    assert_eq!(e.effective_transpose(), -3);

    let mut late = Stage4Engine::new(48_000.0);
    late.apply_program(&program(true, 3));
    on.apply_to(&mut late);
    assert_eq!(late.effective_transpose(), 3);
    late.apply_program(&program(false, 3));
    assert_eq!(late.effective_transpose(), 0, "disabled in the program");
}

#[test]
fn the_stored_value_survives_a_state_capture() {
    let mut e = Stage4Engine::new(48_000.0);
    e.firmware_program_transpose = true;
    e.apply_program(&program(true, 2));
    let state = e.capture_state();
    e.apply_program(&program(false, 0));
    e.apply_state(state);
    assert_eq!(e.effective_transpose(), 2);
}
