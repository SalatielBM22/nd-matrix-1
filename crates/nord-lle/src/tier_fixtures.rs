//! Synthetic DSP chips for the tier tests: no firmware, hand-written parcels.
//!
//! The pass program (short words from [`CODE`]) is: `R1 = DM(I1, 2)` (a circular buffer of the
//! input words), six ALU instructions and one that sets AN, two multiplier operations that write
//! MRF and MRB, `R5 = PASS R1` (AZ follows the loaded word), two conditional computes (`IF EQ` and `IF NE`,
//! flag consumers) and `IF EQ JUMP` over one instruction (a flag-dependent path), `DM(I2, 2) = R1` (a circular buffer of the output
//! words), four NOPs, then the poll `IF TRUE JUMP CODE`. Words written by ARM messages (or, for an
//! FX-like node, by the bus) into the input buffer reach the host through load, compute and
//! store; flags, MR and the float extensions are state the digest does not hash, which is why the
//! tier tests also compare whole cores (`Core::state_mismatch`) tick by tick.
//!
//! ASSUMED: the ALU instructions are entries of `verify::gen::PROGRAM_POOL` (nord-sharc
//! `core/uop/verify/gen/program.rs`, itself ASSUMED there): each decodes as one whole instruction
//! and runs as one straight-line step. The multiplier opcodes `0x44` and `0x84` are product
//! opcodes of `h_fixed` that accumulate into MR (found by running every opcode `0x40..=0xFF` once
//! on the interpreter and keeping those that change MR); that they write MR here is checked by `the_program_exercises_flags_and_mr` in `tier_tests`.

use crate::node::{NodeHandle, TierNode};
use nord_sharc::core::Core;
use nord_sharc::runner::audio_bus::{BusNode, Frame};
use nord_sharc::runner::audio_bus_node::{CoreNode, OutTap};
use nord_sharc::runner::pass::PassConfig;
use nord_sharc::runner::pass_sched::{Engine, PassJob};

/// First short word of the pass program (the VISA code window).
pub const CODE: u32 = 0x12_0000;
/// The poll instruction: the pass ends here.
pub const POLL_PC: u32 = CODE + 45;
/// Mailbox word, a scripted device word that always reads 0 (the pass ends at the first poll).
pub const TRIGGER: u32 = 0x3000_0000;
/// Input circular buffer (4 words, read two at a time).
pub const IN_BASE: u32 = 0x9_8000;
/// Output circular buffer (4 words = 2 frames, written two words per pass).
pub const OUT_BASE: u32 = 0x9_9000;
/// `MODE1.CBUFEN`.
const CBUFEN: u32 = 1 << 24;

/// `R1 = DM(Ii, 2)` post-modify (the encoding of the uop engine's own tests), `write` for
/// `DM(Ii, 2) = R1`.
fn type4b(ii: u16, write: bool) -> [u16; 2] {
    let first = (0x6c7e & !(7 << 9) & !(1 << 8)) | ii << 9;
    [first | if write { 0x80 } else { 0 }, 0x10bf]
}

/// `IF cond <compute c>` (type 2a): condition code in bits 5..1 of the first parcel, the 23-bit
/// compute field in the rest (the encoding of the uop engine's own tests).
fn type2a(cond: u16, c: u32) -> [u16; 3] {
    [0x0100 | cond << 1, (c >> 16) as u16, c as u16]
}

/// Compute field of the multiplier unit (bit 20) with opcode `op`, result register `n`, operands
/// `x` and `y`.
fn mult(op: u32, n: u32, x: u32, y: u32) -> u32 {
    1 << 20 | op << 12 | n << 8 | x << 4 | y
}

/// `R5 = PASS R1`: AZ is set when the loaded input word is zero (opcode `0x21`, found by running
/// every ALU opcode with `R1` zero and non-zero and keeping those where only the first sets AZ).
fn pass_r1() -> [u16; 3] {
    type2a(31, 0x21 << 12 | 5 << 8 | 1 << 4 | 2)
}

/// `IF EQ JUMP target` (cond 0), `target` a short-word address.
fn jump_eq(target: u32) -> [u16; 3] {
    [0x0600, (target >> 16) as u16, target as u16]
}

/// The parcels of the pass program, `CODE..POLL_PC + 3`.
pub fn program() -> Vec<u16> {
    let mut p = Vec::new();
    p.extend(type4b(1, false));
    for ins in [
        &[0x0f0e, 0x3eb0, 0xf34d][..],
        &[0x0180, 0x1ecc],
        &[0x018d, 0xa4ce],
        &[0x0188, 0x2be4],
        &[0x018e, 0x3bbe],
        &[0xc8be],
        &[0x01d9, 0x602e],
    ] {
        p.extend_from_slice(ins);
    }
    p.extend(type2a(31, mult(0x44, 3, 1, 14)));
    p.extend(type2a(31, mult(0x84, 4, 11, 4)));
    p.extend(pass_r1()); // AZ from the loaded word
    p.extend(type2a(0, 0x1ecc)); // IF EQ <ALU>
    p.extend(type2a(1, 0x2be4)); // IF NE <ALU>
    p.extend(pass_r1());
    p.extend(jump_eq(CODE + 39)); // skips the next instruction when AZ (the loaded word was 0)
    p.extend([0x0180, 0x1ecc]);
    p.extend(type4b(2, true));
    p.extend([0x0001; 4]);
    p.extend([0x063e, 0x0012, 0x0000]);
    p
}

/// A core idling at [`POLL_PC`] with the circular buffers set up.
pub fn synth_core() -> Core {
    let mut c = Core::new(&[]);
    for (k, parcel) in program().iter().enumerate() {
        c.dm_write(CODE + k as u32, u32::from(*parcel)).unwrap();
    }
    for (reg, base) in [(1, IN_BASE), (2, OUT_BASE)] {
        (c.i[reg], c.b[reg], c.l[reg]) = (base, base, 4);
    }
    // non-zero operands everywhere, so no product is trivially zero
    for (n, r) in c.r.iter_mut().enumerate() {
        *r = 0x3F00_0000 + 0x1_2345 * n as u32;
    }
    c.mode1 |= CBUFEN;
    c.preset_device(TRIGGER, 0);
    c.pc = POLL_PC;
    c
}

fn job(name: &str) -> PassJob {
    PassJob {
        name: name.into(),
        core: synth_core(),
        cfg: PassConfig {
            trigger: TRIGGER,
            idle_pc: POLL_PC,
            max_steps: 1000,
            irq: None,
        },
        msgs: Vec::new(),
        msg_base: 0,
        ping_pong: None,
        fx: None,
        isr: None,
        engine: Engine::Interp,
    }
}

/// A tone-chip-like node: no input, 2 frames out per pass, every tick.
pub fn tone_node(name: &str) -> CoreNode {
    CoreNode::new(
        job(name),
        None,
        OutTap::Block {
            base: OUT_BASE,
            frames: 2,
            sign: 1.0,
        },
        1,
    )
}

/// An FX-like node: 2 frames in from the bus (written at [`IN_BASE`]), 2 out, every second tick.
pub fn fx_node(name: &str) -> CoreNode {
    CoreNode::new(
        job(name),
        Some((IN_BASE, 2)),
        OutTap::Block {
            base: OUT_BASE,
            frames: 2,
            sign: 1.0,
        },
        2,
    )
}

/// [`tone_node`] as a tier-capable node.
pub fn pass_node(name: &str) -> (TierNode, NodeHandle) {
    TierNode::pass(tone_node(name))
}

/// A bus node with no core, no input and one fixed frame (stands in for SY/SMP).
pub struct SyntheticOther;

impl BusNode for SyntheticOther {
    fn in_frames(&self) -> usize {
        0
    }
    fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
        Ok(vec![[0.25, -0.25]; 2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_sharc::runner::system::lean_pass;

    #[test]
    fn the_program_is_where_the_poll_loop_expects_it() {
        assert_eq!(CODE as usize + program().len(), POLL_PC as usize + 3);
        let mut c = synth_core();
        for (k, p) in program().iter().enumerate() {
            assert_eq!(c.dm_read(CODE + k as u32), Ok(u32::from(*p)));
        }
        assert_eq!(c.pc, POLL_PC);
    }

    #[test]
    fn a_pass_runs_the_whole_program_and_returns_to_the_poll_instruction() {
        let mut n = tone_node("t");
        let (steps, idle) = lean_pass(&mut n.job.core, &n.job.cfg);
        assert!(idle, "returned to the poll loop");
        assert_eq!(n.job.core.pc, POLL_PC);
        // the poll jump and 20 or 21 instructions (`IF EQ JUMP` skips one when AZ)
        assert!((21..=22).contains(&steps), "{steps}");
    }

    #[test]
    fn words_in_the_input_buffer_reach_the_output_through_the_pass() {
        let mut n = tone_node("t");
        n.job.core.dm_write(IN_BASE, 0.5f32.to_bits()).unwrap();
        let out = n.run_pass(&[]).unwrap();
        assert_eq!(out.len(), 2);
        // the compute instructions may change R1; what is stored is what R1 held at the store
        let stored = n.job.core.dm_read(OUT_BASE).unwrap();
        assert_eq!(out[0][0].to_bits(), stored);
    }

    #[test]
    fn the_fx_like_node_takes_two_frames_and_runs_every_second_tick() {
        let n = fx_node("f");
        assert_eq!((n.in_frames(), n.every()), (2, 2));
        let (mut t, _) = pass_node("p");
        assert_eq!(t.run_pass(&[]).unwrap().len(), 2);
        assert_eq!(SyntheticOther.in_frames(), 0);
        assert_eq!(SyntheticOther.run_pass(&[]).unwrap()[0], [0.25, -0.25]);
    }
}
