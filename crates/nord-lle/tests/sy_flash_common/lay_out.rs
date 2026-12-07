//! Lays a file out as SY flash blocks (shared by the sample flash tests); the layout code lives in
//! `nord_lle::ffs_image`.
#![allow(dead_code)]

use nord_arm::machine::flash_dev::FlashDevice;
use nord_lle::ffs_image::{self, SY};

/// Data bytes per SY block.
pub const DATA: usize = SY.data_bytes;

/// SY layout of `file` from block `first`, keyed `(id, 0..)`. Returns the block count.
pub fn lay_out(d: &mut FlashDevice, first: u32, id: u32, file: &[u8]) -> u32 {
    ffs_image::lay_out(d, SY, first, id, file)
}
