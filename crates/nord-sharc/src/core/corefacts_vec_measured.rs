//! The ADSP-2157x interrupt latch bits against the ADSP-21571 simulator.
//!
//! VERIFIED: `corefacts_vec_measured.txt` (names in `corefacts_vec_names.json`) is the output of
//! `gen_corefacts_probe.py vec --plus` on the CCES 2.12.1 ADSP-21571 cycle-accurate simulator
//! (2026-12-04, interrupts off, `IMASK` 0). Each test replays one group on a SHARC+ `Core` and
//! compares `IRPTL` (and `STKY` where the source sets it) word for word.
use super::probe_fixture::measured;
use super::Core;

const MEASURED: &str =
    include_str!("../../../../docs/research/sharc-seq/corefacts_vec_measured.txt");
const NAMES: &str = include_str!("../../../../docs/research/sharc-seq/corefacts_vec_names.json");

/// The measured word `name` (for example `vec.timer.irptl`).
fn word(name: &str) -> u32 {
    let names: Vec<&str> = NAMES
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|n| n.starts_with("vec."))
        .collect();
    let i = names
        .iter()
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("no word {name}"));
    measured(MEASURED)[i]
}

fn plus_core() -> Core {
    let mut c = Core::new(&[]);
    c.sharc_plus = true;
    c
}

/// A software write latches every bit 2..=31 of `IRPTL` (EMUI and RSTI were not probed), so every
/// number of the 2157x map has its own latch, reserved vectors included.
#[test]
fn software_latches_of_every_irptl_bit_match_the_simulator() {
    for b in 2..32 {
        let mut c = plus_core();
        c.write_irptl(1 << b);
        assert_eq!(
            c.read_ureg(0x7A),
            word(&format!("vec.sw{b}.irptl")),
            "bit {b}"
        );
    }
}

/// The core timer latches `TMZHI` (bit 11) and `TMZLI` (bit 22) together.
#[test]
fn the_timer_latches_bits_11_and_22() {
    let mut c = plus_core();
    c.write_ureg(0x6F, 8); // TCOUNT
    c.write_ureg(0x6E, 8); // TPERIOD
    c.write_ureg(0x74, 1 << 5); // MODE2.TIMEN
    assert_eq!(c.run(40), None);
    assert_eq!(c.read_ureg(0x7A), word("vec.timer.irptl"));
    assert_eq!(c.read_ureg(0x7A), 1 << 11 | 1 << 22);
}

/// A wrap of `I7` / `I15` latches `CB7I` (bit 5) / `CB15I` (bit 21) and sets `CB7S` / `CB15S`.
#[test]
fn circular_buffer_wraps_latch_bits_5_and_21() {
    for (n, wraps) in [(7, 1), (15, 2)] {
        let mut c = plus_core();
        c.latch_cb_overflow();
        assert_eq!(c.read_ureg(0x7A), word(&format!("vec.cb{n}_inside.irptl")));
        c.cb_wrap.set(wraps);
        c.latch_cb_overflow();
        assert_eq!(
            c.read_ureg(0x7A),
            word(&format!("vec.cb{n}_wrap.irptl")),
            "CB{n}I"
        );
        let stky = c.read_ureg(0x78);
        assert_eq!(stky, word(&format!("vec.cb{n}_wrap.stky")), "STKY CB{n}S");
    }
}

/// Fixed overflow, float overflow, float underflow (multiplier) and float invalid latch bits
/// 23 to 26.
#[test]
fn arithmetic_exceptions_latch_bits_23_to_26() {
    for (tag, sticky) in [
        ("fixi", 1 << 2),
        ("fltoi", 1 << 1),
        ("fltui_mul", 1 << 8),
        ("fltii", 1 << 5),
    ] {
        let mut c = plus_core();
        c.note_arith_exception(false, sticky);
        assert_eq!(
            c.read_ureg(0x7A),
            word(&format!("vec.{tag}.irptl")),
            "{tag}"
        );
    }
}

/// The vector numbers of the map are exactly the bits measured above.
#[test]
fn the_vector_map_numbers_equal_the_measured_bits() {
    use super::vectors::Event::*;
    let m = plus_core().vector_map();
    for (e, tag) in [
        (Tmzhi, "timer"),
        (Cb7i, "cb7_wrap"),
        (Cb15i, "cb15_wrap"),
        (Fixi, "fixi"),
        (Fltoi, "fltoi"),
        (Fltii, "fltii"),
    ] {
        let bits = word(&format!("vec.{tag}.irptl"));
        assert_ne!(bits & 1 << m.event(e), 0, "{e:?}");
    }
}
