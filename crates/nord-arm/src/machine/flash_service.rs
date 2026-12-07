//! The DSP flash read service per chip: the mailbox words the ARM writes and the staging window it
//! reads back (`docs/research/ffs-mount.md`, s3).
//!
//! | Chip | claim | address | count | staging | Source | Tag |
//! |---|---|---|---|---|---|---|
//! | SY | `DM(0x93DF6)` | `DM(0xB6000)` | `DM(0xB6001)` | `DM(0x93FF7..)` | SY listing `0x1C08DB` | VERIFIED |
//! | SMP | none | `DM(0xB637B)` | `DM(0xB637C)` | `DM(0x96000..)` | SMP image `dsp_image_4_SMP.bin`: handler at `0x9BEE` reads `0xB637B`/`0xB637C`, clears the count first thing (`DM(0xB637C) = M0`), stages at `R7 = 0x96000`; dispatched by `IF NE CALL 0x1C0F9B` on a non-zero count (`0x9B9A..0x9BA2`) | VERIFIED (listing); the order of the two halfwords in a staged word ASSUMED equal to the SY's |
//!
//! The checksum job go word (the ARM writes a non-zero count, the DSP clears it before it reads the
//! list): SY `DM(0xB6510)` (listing `0x1C08C8`, clear at `0x1C09BF`), SMP `DM(0x9409F)` (SMP image:
//! `R0 = DM(0x9409F)` then `DM(0x9409F) = M0` at `0x9D96..0x9D9C`, list pointer `DM(0x940A0)`; the
//! caller `IF NE CALL 0x1C105C` at `0x9BA8` polls the same word). VERIFIED (listing); the ARM wrote
//! `DM(0x9409F) = 1` and stalled at pc `0xC0248958` until the clear existed (run).
//!
//! The ARM side sends `(halfword address = byte position / 2, count = bytes / 4)`: VERIFIED by
//! `tests/ffs_mount_smp.rs` (a read at byte `0xFC` sends `0xB637B = 0x7E`, `0xB637C = 3`).

/// Mailbox of one chip's read service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service {
    /// Word that must be non-zero while the bus is claimed (`None`: no claim word).
    pub claim: Option<u32>,
    pub addr: u32,
    pub count: u32,
    pub staging: u32,
    /// Checksum job go word.
    pub cks_go: u32,
}

pub const SY: Service = Service {
    claim: Some(0x93DF6),
    addr: 0xB6000,
    count: 0xB6001,
    staging: 0x93FF7,
    cks_go: 0xB6510,
};
pub const SMP: Service = Service {
    claim: None,
    addr: 0xB637B,
    count: 0xB637C,
    staging: 0x96000,
    cks_go: 0x9409F,
};

/// The service of comm index `chip` (3 SY, 4 SMP).
pub fn of_chip(chip: u32) -> Option<Service> {
    match chip {
        3 => Some(SY),
        4 => Some(SMP),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_chips_have_their_own_mailboxes() {
        assert_eq!(of_chip(3), Some(SY));
        assert_eq!(of_chip(4), Some(SMP));
        assert_eq!(of_chip(1), None);
        assert_eq!(SMP.count, SMP.addr + 1);
        assert_eq!(SY.count, SY.addr + 1);
        assert!(SMP.claim.is_none() && SY.claim.is_some());
    }
}
