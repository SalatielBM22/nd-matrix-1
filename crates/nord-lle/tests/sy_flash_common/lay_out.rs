//! Lays a file out as SY flash blocks (shared by the sample flash tests).
#![allow(dead_code)]

use super::{header, BLOCK_WORDS, DATA_AT};
use nord_arm::machine::flash_dev::FlashDevice;

/// Data bytes per block (`[device + 0x14]`, boot dump) and the stream header before the file:
/// length, two words (EMPIRICAL: `lookup` returns the length from word 0; word 1 only has to differ
/// from `0xFFFF_FFFF`, word 2 is never read in these tests).
pub const DATA: usize = 0xFF80;
pub const STREAM_HEAD: usize = 12;

/// Lays `file` out as blocks from `first` keyed `(id, 0..)`: the stream `length, 0, 0, file` as
/// big endian halfwords from halfword `0x40` of each block. Returns the block count.
pub fn lay_out(d: &mut FlashDevice, first: u32, id: u32, file: &[u8]) -> u32 {
    let mut stream = Vec::with_capacity(file.len() + STREAM_HEAD);
    stream.extend_from_slice(&(file.len() as u32).to_le_bytes());
    stream.extend_from_slice(&[0u8; 8]);
    stream.extend_from_slice(file);
    let blocks = stream.len().div_ceil(DATA) as u32;
    for b in 0..blocks {
        header(d, first + b, id, b);
        let part = &stream[b as usize * DATA..stream.len().min((b as usize + 1) * DATA)];
        for (i, c) in part.chunks(2).enumerate() {
            let hw = (u32::from(c[0]) << 8) | u32::from(*c.get(1).unwrap_or(&0));
            d.array
                .insert((first + b) * BLOCK_WORDS + DATA_AT + i as u32, hw);
        }
    }
    blocks
}
