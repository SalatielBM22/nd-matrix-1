//! Sends the DSP tables of a bound sample's `\0sty` chunk, which the stand-in bind does not.
//!
//! [`crate::sample_bind::bind_samples`] runs the firmware's sample loader and slot binder, but on
//! this boot nothing then applies the parsed `sty` struct to the synth layer or calls the routines
//! that send the resulting words to ORG and PNO (`docs/research/sample-style-chunk.md`). Without
//! them those DSP tables stay zero. [`send_sty`] calls both directly. What schedules them on the
//! board was not traced, so this is an opt-in diagnostic stand-in.

use nord_arm::machine::{Machine, Stop};

use crate::sample_bind::{LAYER_TABLE, SLOT_LIST};
use crate::sound_bind::CALL_BUDGET;

/// VERIFIED (run, `tools/sty_apply_map.py`, v1.66): the apply routine `(block, struct)`, the offset
/// of the parameter block in the synth layer object and of the parsed struct in the sample object.
pub const APPLY: u32 = 0xC01C_1ACC;
pub const BLOCK: u32 = 0x238;
pub const STRUCT: u32 = 0xFC;
/// VERIFIED (run, `tools/sty_send_map.py`, v1.66): the `+4` word of the eight group objects of the
/// block, each a routine taking the block address and sending host-to-DSP words.
pub const SENDERS: [u32; 8] = [
    0xC01B_D218,
    0xC01B_D084,
    0xC01B_CD2C,
    0xC01B_F77C,
    0xC01B_F400,
    0xC01B_C5C0,
    0xC01B_E108,
    0xC01B_BE4C,
];

fn call(m: &mut Machine, addr: u32, args: &[u32]) -> Result<(), String> {
    match m.call_preserving(addr, args, CALL_BUDGET).1 {
        Stop::Until => Ok(()),
        stop => Err(format!("routine {addr:#010x} did not return: {stop:?}")),
    }
}

/// Applies the `sty` struct of the sample in slot 0 of every layer in `layers` and sends its DSP
/// words (the messages join the machine's queue). `Err` when a layer has no sample object or a
/// routine does not return.
pub fn send_sty(m: &mut Machine, layers: &[u32]) -> Result<(), String> {
    for &l in layers {
        // each pointer is checked before the next read goes through it
        let layer = m.read32(LAYER_TABLE + 4 * l);
        let list = match layer {
            0 => 0,
            _ => m.read32(layer + SLOT_LIST),
        };
        let sample = match list {
            0 => 0,
            _ => m.read32(list),
        };
        if sample == 0 {
            return Err(format!("layer {l} has no sample object to take `sty` from"));
        }
        call(m, APPLY, &[layer + BLOCK, sample + STRUCT])?;
        for sender in SENDERS {
            call(m, sender, &[layer + BLOCK])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer with one sample object; the apply routine is `str r1,[r0]; bx lr` and sender `i`
    /// is `ldr r1,[r0]; add r1,#(1 << i); str r1,[r0]; bx lr`. Synthetic, no firmware (D20).
    fn machine() -> Machine {
        let mut m = Machine::new();
        m.bus.mem.map(0x9000_0000, 0x0100_0000);
        let (layer, list, sample) = (0x9000_1000u32, 0x9000_2000u32, 0x9000_3000u32);
        m.write32(LAYER_TABLE, layer);
        m.write32(layer + SLOT_LIST, list);
        m.write32(list, sample);
        for (i, w) in [0xE580_1000u32, 0xE12F_FF1E].iter().enumerate() {
            m.write32(APPLY + 4 * i as u32, *w);
        }
        for (n, sender) in SENDERS.into_iter().enumerate() {
            // `add r1, r1, #(1 << n)`: a missing or doubled sender changes the sum
            let add = 0xE281_1000 | (1u32 << n);
            for (i, w) in [0xE590_1000u32, add, 0xE580_1000, 0xE12F_FF1E]
                .iter()
                .enumerate()
            {
                m.write32(sender + 4 * i as u32, *w);
            }
        }
        m.cpu.r[13] = 0x9000_F000;
        m
    }

    #[test]
    fn the_apply_routine_gets_the_struct_and_every_sender_runs_once() {
        let mut m = machine();
        send_sty(&mut m, &[0]).unwrap();
        assert_eq!(m.read32(0x9000_1000 + BLOCK), 0x9000_3000 + STRUCT + 0xFF);
    }

    #[test]
    fn a_layer_without_a_sample_is_an_error() {
        let mut m = machine();
        m.write32(0x9000_2000, 0);
        assert!(send_sty(&mut m, &[0]).unwrap_err().contains("layer 0"));
        assert_eq!(send_sty(&mut m, &[]), Ok(()));
        // a null list is not read through, whatever address 0 holds
        m.write32(0, 0x9000_3000);
        m.write32(0x9000_1000 + SLOT_LIST, 0);
        assert!(send_sty(&mut m, &[0]).is_err());
    }
}
