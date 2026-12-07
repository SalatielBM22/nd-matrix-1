//! Offline sound library manager ("ND Manager"; Portuguese name "Gerenciador ND").
//!
//! Opens Nord Stage 4 backups (`.ns4b`) and Sound Manager bundles (`.ns4pbundle`) without the
//! instrument, places programs from any open library into the banks of a base backup (copying
//! the pianos and samples they use when the base lacks them), moves, renames and clears
//! programs, saves the result as a new `.ns4b`, and exports chosen programs as a `.ns4pbundle`.
//! The window (`ui`, feature `app`) is a thin layer over these modules; every operation is
//! tested here.

pub mod bundle;
pub mod error;
pub mod library;
pub mod plan;
pub mod save;
#[cfg(feature = "app")]
pub mod ui;

/// Banks of a Nord Stage 4 program library (`A..H`).
/// VERIFIED: `bank_index` `0..7` in the `.ns4p` header; the Factory Restore fills A-F, G-H empty
/// (`docs/specs/cbin-and-presets.md` section 2, `SlotIndex` tests in `nord-core`).
pub const BANKS: u16 = 8;

/// Programs per bank. VERIFIED: `location_index` `0..63` (same source as [`BANKS`]).
pub const PER_BANK: u16 = 64;

/// Bank letter shown to the user (`0` -> `A`).
pub fn bank_letter(bank: u16) -> char {
    (b'A' + bank.min(BANKS - 1) as u8) as char
}

/// `"A:11"` style label of a slot, as on the instrument (page and position 1-based, 8 per page).
pub fn slot_label(bank: u16, loc: u16) -> String {
    format!("{}:{}{}", bank_letter(bank), loc / 8 + 1, loc % 8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_labels_follow_the_panel_bank_page_and_position() {
        assert_eq!(slot_label(0, 0), "A:11");
        assert_eq!(slot_label(0, 7), "A:18");
        assert_eq!(slot_label(0, 8), "A:21");
        assert_eq!(slot_label(7, 63), "H:88");
        assert_eq!(bank_letter(9), 'H');
    }
}
