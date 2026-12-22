# Order and ticks of the Vox key weights

**Checked:** 2026-12-22
**Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin` (OS v1.66): key handler `0xC0225D78`, queue stagger `0xC0225590`, drain `0xC022430C`; `tools/arm_vox_queue.py` on the `arm_zone_capture` rig.
**Question:** when do the weights of the footage slots outside the default program arrive?

## 1. Answer

The delay belongs to the queue position, not to the slot. `vox_timeline.rs` gave each slot a fixed delay; that is right for the default drawbars only when `note mod 4 = 0`.

| Step | Rule | Status |
|---|---|---|
| Messages | one per lit level slot, in slot order; value = running sum of its row | VERIFIED (run) |
| Key-down order | the row list is rotated by `note & (2^floor(log2 n) - 1)`: entry `i` goes to position `(i + k) mod n`; messages of one row keep slot order | VERIFIED (127 of 127) |
| Key-up order | the key-down row order reversed; a shared row releases its slots in slot order | VERIFIED (127 of 127) |
| Key-down ticks | position 0 at 3; position `p >= 1` at `17 + 30 d`, `d = min(max(p - (2 if n <= 8 else 3), 0), 5)` | VERIFIED (127 of 127, one drain phase) |
| Key-up ticks | position 0 at 1; later ones at `7 + 30 d` | VERIFIED (127 of 127, one drain phase) |
| Drain phase 17 / 7 | a 30 tick drain that free-runs against the keys | ASSUMED (a note-off 260 ticks after the note-on gave 3 and 27) |
| Octave shift | the note that rotates is the shifted one, as for the rows | ASSUMED |

```bash
python tools/arm_vox_queue.py verify target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap
```

## Implications

- Opt-in `--vox-key-queue on` (D1089) applies the law; the default render is unchanged.
- The audible effect is a change of which footage speaks first from key to key, over up to 167 ticks (7 ms at 24 kHz).

## Follow-ups

1. Flip the default after the owner accepts it.
2. The drain phase against real key events.
