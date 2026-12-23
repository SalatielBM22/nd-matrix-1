//! Interrupt vector numbers of the SHARC core: names, priorities and where each vector's latch
//! bit lives in IRPTL or LIRPTL (PRM Table B-2, A-12 and A-13).

/// Number of interrupt vectors (priorities 0 = EMUI, highest, to 41 = SFT3I, lowest).
pub const VECTOR_COUNT: usize = 42;

/// Mnemonics of the vectors in priority order (Table B-2); index 7 is reserved.
/// VERIFIED: order and numbering equal the 42 four-word entries of ADI's ADSP-214xx vector table
/// (`SHARC/lib/src/crt_src/int_vector_code_214xx.asm`, CCES 2.12.1), checked by
/// `python tools/check_cces_vectors.py`.
const NAMES: [&str; VECTOR_COUNT] = [
    "EMUI", "RSTI", "IICDI", "SOVFI", "TMZHI", "SPERRI", "BKPI", "RSV7", "IRQ2I", "IRQ1I", "IRQ0I",
    "P0I", "P1I", "P2I", "P3I", "P4I", "P5I", "P6I", "P7I", "P8I", "P9I", "P10I", "P11I", "P12I",
    "P13I", "P14I", "P15I", "P16I", "P17I", "P18I", "CB7I", "CB15I", "TMZLI", "FIXI", "FLTOI",
    "FLTUI", "FLTII", "EMULI", "SFT0I", "SFT1I", "SFT2I", "SFT3I",
];

/// Vector number of a mnemonic such as `P4I` or of a decimal/hex number below [`VECTOR_COUNT`].
pub fn vector_by_name(name: &str) -> Option<u8> {
    let upper = name.to_ascii_uppercase();
    if let Some(i) = NAMES.iter().position(|n| *n == upper) {
        return Some(i as u8);
    }
    let n = match upper.strip_prefix("0X") {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => upper.parse().ok()?,
    };
    (n < VECTOR_COUNT as u32).then_some(n as u8)
}

/// Vector numbering of a core: the ADSP-214xx table (SHARC cores of the SY1SY2 and SMP images,
/// ADSP-21489) or the ADSP-2157x SHARC+ table (FX, PNO and ORG images), chosen by
/// `Core::sharc_plus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorMap {
    Sharc214,
    Sharc215,
}

/// Interrupts that core logic raises by meaning, not by number (stack and circular-buffer
/// overflow, core timer, arithmetic exceptions); [`VectorMap::event`] gives the vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Sovfi,
    Cb7i,
    Cb15i,
    Tmzhi,
    Tmzli,
    Fixi,
    Fltoi,
    Fltui,
    Fltii,
}

/// Mnemonics of the ADSP-2157x vectors; the vector number is the `IRPTL` bit and the table slot
/// (`""` = reserved). VERIFIED: names and ids = the `ADI_CID_*` list of the `__ADSP215xx__` block
/// of CCES 2.12.1 `SHARC/include/interrupt.h` (id byte 3 = vector), and the `0x04 * n` offsets of
/// `SHARC/lib/src/crt_src/int_vector_code_SC5XX.asm`; `python tools/check_cces_vectors.py`.
/// MEASURED on the ADSP-21571 simulator: SOVFI = 7 (`corefacts_ovf3..6`, IRPTL = 0x80) and the
/// `IRPTL` bit of TMZHI 11, TMZLI 22, CB7I 5, CB15I 21, FIXI 23, FLTOI 24, FLTUI 25, FLTII 26, plus
/// software latching of every bit 2..=31 (`corefacts_vec_measured.rs`, max err 0 bits).
const NAMES_215: [&str; VECTOR_COUNT_215] = [
    "EMUI", "RSTI", "", "PARI", "ILOPI", "CB7I", "IICDI", "SOVFI", "ILADI", "", "", "TMZHI",
    "BKPI", "", "", "SECI", "", "", "", "", "RINSEQI", "CB15I", "TMZLI", "FIXI", "FLTOI", "FLTUI",
    "FLTII", "EMULI", "SFT0I", "SFT1I", "SFT2I", "SFT3I",
];
/// Number of ADSP-2157x vectors.
pub const VECTOR_COUNT_215: usize = 32;

impl VectorMap {
    /// Number of vectors of this table.
    pub fn count(self) -> usize {
        match self {
            VectorMap::Sharc214 => VECTOR_COUNT,
            VectorMap::Sharc215 => VECTOR_COUNT_215,
        }
    }

    /// Vector of an event. 214xx: PRM Table B-2. 2157x: `ADI_CID_*` ids (see [`NAMES_215`]).
    pub fn event(self, e: Event) -> u8 {
        let n = match self {
            VectorMap::Sharc214 => [3, 30, 31, 4, 32, 33, 34, 35, 36],
            VectorMap::Sharc215 => [7, 5, 21, 11, 22, 23, 24, 25, 26],
        };
        n[e as usize]
    }

    /// Where the latch of `v` lives. 2157x has no `LIRPTL`: vector = `IRPTL` bit (VERIFIED, ids).
    pub(super) fn slot(self, v: u8) -> Slot {
        match self {
            VectorMap::Sharc214 => slot(v),
            VectorMap::Sharc215 => Slot::Irptl(v as u32),
        }
    }

    /// Vectors whose entry pushes the status stack in hardware. 214xx: VERIFIED. 2157x, measured
    /// with `irq_status_probe.py` on the ADSP-21571 simulator
    /// (`docs/research/sharc-assumed-forms.md`): VERIFIED for `TMZHI`, `TMZLI`, `SFT0I` and
    /// `SFT3I`; EMPIRICAL for `SECI` (`seci_push_probe.py`, ADSP-21573 functional simulator, a
    /// sibling chip, with `SFT0I` as control); ASSUMED for `SFT1I`/`SFT2I` (same family, they do
    /// not latch there) and for every other vector not pushing (they do not latch from software).
    pub(super) fn pushes_status(self, v: u8) -> bool {
        match self {
            VectorMap::Sharc214 => super::interrupts::PUSHES_STATUS.contains(&v),
            VectorMap::Sharc215 => [11, 15, 22, 28, 29, 30, 31].contains(&v),
        }
    }

    /// Vector number of a mnemonic or a number below [`VectorMap::count`].
    pub fn by_name(self, name: &str) -> Option<u8> {
        if self == VectorMap::Sharc214 {
            return vector_by_name(name);
        }
        let upper = name.to_ascii_uppercase();
        if let Some(i) = NAMES_215.iter().position(|n| !n.is_empty() && *n == upper) {
            return Some(i as u8);
        }
        let n = match upper.strip_prefix("0X") {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => upper.parse().ok()?,
        };
        (n < VECTOR_COUNT_215 as u32).then_some(n as u8)
    }
}

/// Where the latch bit of a vector lives: a bit of IRPTL, or a bit pair of LIRPTL (latch bit `j`,
/// mask bit `10 + j`, mask pointer `20 + j`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    Irptl(u32),
    Lirptl(u32),
}

/// VERIFIED against PRM Table A-12 / A-13: vectors 0-16 are IRPTL bits 0-16, 17-24 are `P6I-P13I`
/// (LIRPTL 0-7), 25-27 are `P14I-P16I` (IRPTL 17-19), 28-29 are `P17I/P18I` (LIRPTL 8-9) and
/// 30-41 are IRPTL bits 20-31.
pub(super) fn slot(v: u8) -> Slot {
    match v {
        0..=16 => Slot::Irptl(v as u32),
        17..=24 => Slot::Lirptl(v as u32 - 17),
        25..=27 => Slot::Irptl(v as u32 - 8),
        28 | 29 => Slot::Lirptl(v as u32 - 20),
        _ => Slot::Irptl(v as u32 - 10),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_numbers_map_to_latch_bits() {
        assert_eq!(slot(11), Slot::Irptl(11)); // P0I
        assert_eq!(slot(15), Slot::Irptl(15)); // P4I
        assert_eq!(slot(17), Slot::Lirptl(0)); // P6I
        assert_eq!(slot(25), Slot::Irptl(17)); // P14I
        assert_eq!(slot(28), Slot::Lirptl(8)); // P17I
        assert_eq!(slot(30), Slot::Irptl(20)); // CB7I
        assert_eq!(slot(41), Slot::Irptl(31)); // SFT3I
        assert_eq!(vector_by_name("p4i"), Some(15));
        assert_eq!(vector_by_name("0x29"), Some(41));
        assert_eq!(vector_by_name("42"), None);
        assert_eq!(vector_by_name("nope"), None);
    }

    #[test]
    fn the_2157x_map_uses_the_irptl_bit_as_vector() {
        let m = VectorMap::Sharc215;
        assert_eq!(m.count(), 32);
        assert_eq!(m.event(Event::Sovfi), 7);
        assert_eq!(m.slot(7), Slot::Irptl(7));
        assert_eq!(m.slot(31), Slot::Irptl(31));
        assert_eq!(m.by_name("seci"), Some(15));
        assert_eq!(m.by_name("SFT3I"), Some(31));
        assert_eq!(m.by_name("32"), None);
        assert_eq!(m.by_name("P4I"), None);
        for (v, n) in NAMES_215.iter().enumerate() {
            if !n.is_empty() {
                assert_eq!(m.by_name(n), Some(v as u8));
            }
        }
        assert_eq!(VectorMap::Sharc214.event(Event::Sovfi), 3);
        assert_eq!(VectorMap::Sharc214.event(Event::Fltii), 36);
        assert!(m.pushes_status(11) && !m.pushes_status(4));
        // timer vectors, SFT0I..SFT3I (`irq_status_probe.py`, ADSP-21571) and SECI (`seci_push_probe.py`)
        assert!([11, 15, 22, 28, 29, 30, 31]
            .iter()
            .all(|&v| m.pushes_status(v)));
        assert!(!m.pushes_status(5), "CB7I is not measured");
    }
}
