//! Native lowering of the data-memory transfers for the whole-pass AOT (bean `ns4-lle3`): the
//! `DM`/`PM` loads and stores of Types 3, 4, 14, 15 and 16 and the `MODIFY` of Type 7, resolved at
//! generation time into a [`MemXfer`] constant. [`Core::aot_xfer`] is the interpreter's own
//! sequence for these forms (`moves.rs::mem_transfer_with`, `moves_types.rs::exec_move`) with the
//! decoding done once and the data access reduced to the internal-SRAM fast path.
//!
//! Scope, everything else stays on the interpreter (`aot_item`):
//! unconditional forms only (`IF` condition 31), no long-word (`LW`) access, no ISA-mode code.
//!
//! The fast path is exact because the block guard (`Core::aot_ready`) requires no peripheral
//! model, no data watch and no JIT: then `dm_read` of a SRAM word is the flat-image read and
//! `dm_write` the flat-image write plus the decode-cache invalidation, which only matters inside
//! the cached-code extent. Provenance: VERIFIED against the interpreter by
//! `xfer_equals_the_interpreter_on_random_states` (every form, SIMD and scalar) and by the
//! whole-pass differential on the real ORG core 2 pass (`docs/research/sharc-lle-realtime.md`).
//!
//! | File | Content |
//! |---|---|
//! | `types.rs` | [`MemXfer`], [`Addr`], [`Data`] |
//! | `decode.rs` | instruction word to [`MemXfer`] (`from_insn`, `from_decoded`) |
//! | `rust.rs` | the [`MemXfer`] as a Rust expression for the generated module |
//! | `access.rs` | the SRAM fast path of a data word (`aot_rd`, `aot_wr`) |
//! | `compute.rs` | the compute field of a transfer, shared helpers |
//! | `regform.rs` | the register forms of [`Core::aot_xfer`] |
//! | `exec.rs` | [`Core::aot_xfer`] and its memory forms |
//! | `support.rs` | test fixture: a form against the interpreter on random states |

mod access;
mod compute;
mod decode;
mod exec;
mod regform;
mod rust;
#[cfg(test)]
mod support;
mod types;

pub(super) use types::{Addr, Data, MemXfer};

/// Normal-word data addresses backed by the flat SRAM image (`memory.rs::SRAM_WORDS`).
#[allow(dead_code)] // only the generated AOT module reaches these
const SRAM_LO: u32 = 0x9_0000;
#[allow(dead_code)]
const SRAM_N: u32 = 0x10_0000 - 0x9_0000;

#[cfg(test)]
mod tests {
    use super::super::memory::SRAM_WORDS;
    use super::*;

    #[test]
    fn the_fast_path_window_is_the_flat_sram_image() {
        assert_eq!(SRAM_LO..SRAM_LO + SRAM_N, SRAM_WORDS);
    }
}
