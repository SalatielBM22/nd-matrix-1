//! Synthetic `bank0_CODE` images for the discovery tests: the same planted functions, data cell
//! witnesses and init array at positions and with branch offsets and pool addresses that depend
//! on the "version", the way a recompile moves them. No firmware word is used.

use super::discover::{CELL_NAMES, CODE_NAMES, INIT_ENTRY};
use super::scan::tests::{bytes, filler};
use super::scan::{fnv1a64, Image};
use super::Layout;

/// Words per image.
pub const WORDS: usize = 8000;
/// Witness windows planted per data cell.
pub const WITNESS_COUNT: usize = 4;
const CELL_BASE: usize = 5000;
const INIT_AT: usize = 7000;
const VT_AT: usize = 7010;

/// One image and the layout that was planted in it.
pub struct Fixture {
    pub code: Vec<u8>,
    pub layout: Layout,
}

/// Word position of the `k`-th witness of cell `c` in the image of `shift`.
pub fn witness_pos(c: usize, k: usize, shift: usize) -> usize {
    CELL_BASE + 40 * (c * WITNESS_COUNT + k) + shift
}

/// Build the image of one "version": everything moves by `shift` words and the branch offsets
/// and pool addresses change with `bump`.
pub fn fixture(shift: usize, bump: u32) -> Fixture {
    let mut w = filler(WORDS, 77);
    let mut layout = Layout {
        version: 0,
        image_len: WORDS * 4,
        image_hash: 0,
        ..Layout::V166
    };
    for (i, name) in CODE_NAMES.into_iter().enumerate() {
        let pos = 400 + 150 * i + shift;
        let mut body = filler(16, 1000 + i as u32);
        body[3] = 0xEB00_0000 | bump;
        body[5] = 0xC000_0000 + 0x1000 * (bump + 1);
        w[pos..pos + 16].copy_from_slice(&body);
        layout.set(name, Image::addr(pos));
    }
    for (c, name) in CELL_NAMES.into_iter().enumerate() {
        let value = 0xC050_0000 + 0x100 * c as u32 + 0x10 * bump;
        for k in 0..WITNESS_COUNT {
            let pos = witness_pos(c, k, shift);
            let mut body = filler(16, 5000 + (c * WITNESS_COUNT + k) as u32);
            body[0] = 0xE59F_0004; // ldr r0, [pc, #4]: the literal is word 3
            body[3] = value;
            w[pos..pos + 16].copy_from_slice(&body);
        }
        layout.set(name, value);
    }
    let init = [
        INIT_ENTRY,
        Image::addr(1100 + shift),
        Image::addr(1150 + shift),
        Image::addr(1200 + shift),
    ];
    w[INIT_AT..INIT_AT + 4].copy_from_slice(&init);
    for (i, f) in init.into_iter().enumerate() {
        layout.set(&format!("init_array{i}"), f);
    }
    let vt_pos = VT_AT + shift;
    w[vt_pos] = layout.sound_loader;
    layout.sound_manager_vtable = Image::addr(vt_pos);
    let code = bytes(&w);
    layout.image_hash = fnv1a64(&code);
    Fixture { code, layout }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_differ_in_bytes_and_in_every_address() {
        let (a, b) = (fixture(0, 1), fixture(37, 2));
        assert_ne!(a.layout.image_hash, b.layout.image_hash);
        let diff = a.layout.diff(&b.layout);
        // the init entry (first array slot) is fixed code, every other field moved
        assert_eq!(diff.len(), super::super::FIELD_NAMES.len() - 1, "{diff:?}");
        assert_eq!(Image::new(&a.code).len(), WORDS);
    }
}
