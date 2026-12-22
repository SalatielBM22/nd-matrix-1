//! Probes of `library_flash_boot` (fault dump of the main loop's listener list, kernel state),
//! measurement only and opt-in through the environment variables the test documents.

use super::DISPATCH_PC;

/// `pc cpsr level [0x8000C000] flag [0x8000C004] counter [0x80001DB8]`: the kernel words the ISR
/// (`0x800007D8`) saves and restores. The level is 0 in the main thread, 3 in the ISR and 2 in its
/// deferred section; flag and counter are set while that section is open.
pub fn kernel_state(m: &mut nord_arm::machine::Machine) -> String {
    format!(
        "pc {:#x} cpsr {:#x} level {:#x} dsr flag {:#x} counter {:#x}",
        m.cpu.pc(),
        m.cpu.cpsr(),
        m.read32(0x8000_C000),
        m.read32(0x8000_C004),
        m.read32(0x8000_1DB8)
    )
}

/// Prints the last captured listener calls and the words around the failing list slot.
pub fn report_listener_fault(m: &mut nord_arm::machine::Machine) {
    for pc in [0xC00A_0354u32, 0xC00A_035C] {
        let rows = m.call_captures.get(&pc).cloned().unwrap_or_default();
        eprintln!(
            "captures at {pc:#x}: {} (last 6 of r0 r1 r2 lr)",
            rows.len()
        );
        for r in rows.iter().rev().take(6).rev() {
            eprintln!("  {:#x?}", r);
        }
    }
    if let Some(rows) = m.call_captures.get(&DISPATCH_PC) {
        let mut seq: Vec<(u32, u32)> = Vec::new();
        for r in rows {
            let k = (r[1] / 5, (r[2].wrapping_sub(m.cpu.r[11])) / 12);
            if seq.last() != Some(&k) {
                seq.push(k);
            }
        }
        let txt: Vec<String> = seq.iter().map(|(i, l)| format!("{i:#x}@{l}")).collect();
        eprintln!(
            "dispatched ids (id@level, consecutive repeats merged, {} dispatches): {}",
            rows.len(),
            txt.join(" ")
        );
    }
    if let Some(rows) = m.call_captures.get(&0xC00A_0324).cloned() {
        eprintln!(
            "dispatch slots (descriptor ptr, slot index, ring, sp), last 12 of {}:",
            rows.len()
        );
        for r in rows.iter().rev().take(12).rev() {
            let (desc, idx, ring) = (r[0], r[1], r[2]);
            let (head, tail, mask, buf) = (
                m.read32(ring),
                m.read32(ring + 4),
                m.read32(ring + 0xC),
                m.read32(ring + 0x10),
            );
            let slot = buf.wrapping_add(64 * idx);
            let w: Vec<String> = (0..16)
                .map(|k| format!("{:#x}", m.read32(slot + 4 * k)))
                .collect();
            eprintln!("  desc {desc:#x} [desc] {:#x} idx {idx:#x} ring {ring:#x} (head {head:#x} tail {tail:#x} mask {mask:#x} buf {buf:#x}) slot {slot:#x}: {}", m.read32(desc), w.join(" "));
        }
    }
    if let Some(rows) = m.call_captures.get(&0xC00A_0360) {
        let txt: Vec<String> = rows
            .iter()
            .map(|r| {
                format!(
                    "(r7 {:#x} r8 {:#x} r4 {:#x} sp {:#x})",
                    r[0], r[1], r[2], r[3]
                )
            })
            .collect();
        eprintln!("after each listener call: {}", txt.join(" "));
    }
    if let Some(rows) = m.call_captures.get(&0xC00A_0354) {
        let r0s: Vec<String> = rows.iter().map(|r| format!("{:#x}", r[0])).collect();
        eprintln!("listener r0 sequence: {}", r0s.join(" "));
    }
    // the table slot the loop took `r7` from: `ldr r7, [fp, r2, lsl #2]` at 0xC00A0320
    let (fp, r7v) = (m.cpu.r[11], m.cpu.r[7]);
    eprintln!("fp {fp:#x}, r2 {:#x}, sp {:#x}", m.cpu.r[2], m.cpu.r[13]);
    for k in 0..0x2000u32 {
        let a = fp.wrapping_sub(0x4000).wrapping_add(k * 4);
        if m.read32(a) == r7v {
            eprintln!(
                "slot holding r7: {a:#x} (fp {fp:#x} {:+#x})",
                i64::from(a) - i64::from(fp)
            );
        }
    }
    let (r4, r7, r8) = (m.cpu.r[4], m.cpu.r[7], m.cpu.r[8]);
    eprintln!("r4 {r4:#x} r7 {r7:#x} r8 {r8:#x}");
    // the dispatch table: 4 entries of 12 bytes at `fp` (init loop 0xC00A02A4..0xC00A0308): word 0
    // is the base of `count` elements of 0x148 bytes (`[base + 0x148 * id]` is a listener list
    // whose first word is its length), word 1 the count (`[0xC053F27C]`), byte 8 a flag
    let n_const = m.read32(0xC053_F27C);
    eprintln!("[0xC053F27C] (elements per entry) = {n_const:#x}");
    for i in 0..4u32 {
        let e = fp.wrapping_add(12 * i);
        let (base, cnt) = (m.read32(e), m.read32(e + 4));
        let off = r7.wrapping_sub(base);
        eprintln!(
            "table entry {i} at {e:#x}: base {base:#x}, count {cnt:#x}, r7 - base = {off:#x} = \
             {} * 0x148 + {}, one past the array: {:#x}",
            off / 0x148,
            off % 0x148,
            base.wrapping_add(cnt.wrapping_mul(0x148))
        );
    }
    // the rings the dispatcher polls (0xC00A024C..0xC00A0268, 0xC00A03FC..): ring pointer
    // `[0xC05613F4 + 4 * (level + 4 * [0xC0539570 + 4 j])]` for j = 0, 1, 2, level `[0x8000C000]`;
    // a ring is {head, tail, _, mask, buf}, a slot is 64 bytes, its word 0 points at a descriptor
    // whose first word is the message id (0xC00A0318..0xC00A0324)
    let level = m.read32(0x8000_C000);
    eprintln!("dispatch level [0x8000C000] = {level:#x}");
    for j in 0..3u32 {
        let q = m.read32(0xC053_9570 + 4 * j);
        let ring = m.read32(0xC056_13F4 + 4 * (level + 4 * q));
        let (head, tail, mask, buf) = (
            m.read32(ring),
            m.read32(ring + 4),
            m.read32(ring + 0xC),
            m.read32(ring + 0x10),
        );
        eprintln!("ring j={j} q={q:#x} at {ring:#x}: head {head:#x} tail {tail:#x} mask {mask:#x} buf {buf:#x}");
        let mut h = head;
        while h != tail && h.wrapping_sub(head) < 8 {
            let slot = buf.wrapping_add(64 * (h & mask));
            let words: Vec<String> = (0..16)
                .map(|k| format!("{:#x}", m.read32(slot + 4 * k)))
                .collect();
            let desc = m.read32(slot);
            eprintln!(
                "  slot {h:#x} at {slot:#x}: {} | [word0] = {:#x}",
                words.join(" "),
                m.read32(desc)
            );
            h = h.wrapping_add(1);
        }
    }
    // the listener list of the note-on message (id 0x10, level 2): `[list]` = count, then entries
    let list = m.read32(fp.wrapping_add(24)).wrapping_add(0x10 * 0x148);
    let lw: Vec<String> = (0..24)
        .map(|k| format!("{:#x}", m.read32(list + 4 * k)))
        .collect();
    eprintln!(
        "listener list id 0x10 level 2 at {list:#x}: count {:#x}; words: {}",
        m.read32(list),
        lw.join(" ")
    );
    let sp0 = m.read32(m.cpu.r[13]);
    eprintln!(
        "[sp] = {sp0:#x}, [sp+4] = {:#x}, [sp+8] = {:#x}",
        m.read32(m.cpu.r[13] + 4),
        m.read32(m.cpu.r[13] + 8)
    );
    for k in -4i32..4 {
        let a = r8.wrapping_add((k * 4) as u32);
        let o = m.read32(a);
        eprintln!(
            "  [r8{k:+}*4 = {a:#x}] = {o:#x}  -> [{o:#x}] = {:#x}",
            m.read32(o)
        );
    }
}
