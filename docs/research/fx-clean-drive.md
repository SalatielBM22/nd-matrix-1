# The Amp drive of a layer with no amp model (`0x12500A`)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 update (`bank0_CODE.bin`, `bank0_SRAM.bin`, FX core 1 and 2 flat SRAM, PNO core 1 flat SRAM), the `unicorn` ARM harness (`tools/fx_clients.py`, `tools/arm_bulk_tables.py capture`), `sharc-disasm`, the `sharc-fx` oracle. Only derived numbers are committed.
- **Question:** what does `kAmpDrive` do with the amp off, `LP24` or `HP24`? The engine used `tanh((1 + 4 d) x)` ahead of everything else.

## 1. What the ARM installs

The Amp type switch fills the routine slots of a unit in order. `kAmpDrive` writes `kAmpDrive / 127` to the drive routine's target word `c[-0x20]`.

| Amp type | Synth, piano units | Organ unit |
|---|---|---|
| 0 off | EQ, **`0x12500A`** | EQ, **`0x125371`** |
| 1 to 6 amp models | EQ, `0x123243` (the ported `0x1228CF` copy), cabinet | same |
| 7 To Rotary | EQ, `0x125142` (no drive) | EQ, **`0x125371`** |
| 8, 9 `LP24`, `HP24` | EQ, filter `0x124EFA`, **`0x12500A`** | EQ, `0x125261`, **`0x125371`** |

- VERIFIED (ARM harness, units 0, 3, 4; types 0, 7, 8, 9): the words above and the drive word.
- VERIFIED (disassembly): `0x125371` (PNO core 1) is instruction for instruction `0x12500A` (FX core 1), and FX core 2 holds a byte identical copy at `0x124696`.
- The EQ (tone stack copy `0x124E0B` / `0x124D68`) comes **before** the drive.
- Type 7 on the organ unit keeps a drive stage (run under `--fx-clean-drive` on the two organ chains, D1174), which narrows [D1096](../decisions/D1096-amp-type-7-to-rotary-gets-an-opt-in-drive-bypass.md) to synth and piano layers.

## 2. The routine

Per call (4 frames on synth units, 2 on piano and organ units, `c[-0xB]`):

| Step | Equation |
|---|---|
| smoothing | `s <- t + k (s - t)`, `k = 0x3F7A233A`, per channel; both channels use the left `s` |
| gains | `g1 = 128 A(s)`, `g2 = B(s) (16 s + 8)`, `m = min(20 s, 1)` |
| DC blocker | `y = x - x1 + (1 - r) y1`, `r = 0x39BDB6AF` |
| shaper | `v = clip(g2 C(clip(g1 y, c[-0x15])), 3)` |
| mix | `out = x + m (v - x)` |

- `A`, `B`, `C` are word for word the tables of the amp drive stage already in `fw_drive_tables.rs` (129, 129 and 1025 words; compared with the image).
- `128`, `16`, `8`, `3.0` and the block count are ARM boot writes (`boot_log.jsonl`), not image words.
- At `s = 0` the mix is 0: the output is the input bit for bit.

## 3. Port and check

`fx/fw_clean_drive.rs`; golden vectors from the oracle (`tools/fx_clean_drive.py`): a settled setting, a ramp from 0 to the top of the knob, and the 2 frame block. Worst absolute output error 2.0e-7 full scale.

## 4. Level against the engine drive

RMS gain over dry, 440 Hz sine, per-frame stage (port against `tanh`):

| Input peak | Drive 0.1 | 0.25 | 0.5 | 1.0 |
|---:|---|---|---|---|
| 0.02 | -0.7 / +2.9 | +2.3 / +6.0 | +8.1 / +9.5 | +11.6 / +14.0 |
| 0.05 | -0.7 / +2.9 | +2.1 / +6.0 | +6.6 / +9.5 | +4.1 / +13.8 |
| 0.1 | -0.8 / +2.9 | +1.7 / +5.9 | +3.7 / +9.4 | -1.8 / +13.5 |
| 0.3 | -1.4 / +2.6 | -0.6 / +5.3 | -4.6 / +8.0 | -11.2 / +10.6 |

The routine clips, so its level depends on the scale of the samples it gets. **ASSUMED:** engine samples are on the FX bus scale, as for `FwAmpDrive`.

**Update 2026-12-22 (D1198):** the scale is no longer 1. Fed with the oracle's effects-off audio, scale 1 left the three heavy-drive factory programs 4.5 to 6.8 dB low; scale 0.5 brings them within 1.7 dB ([fx-same-input](fx-same-input.md)). The table above is in routine input units.

## Implications

- `FirmwareFx::clean_drive` (on by default since D1198a, `--legacy-clean-drive` opts out) replaces the `tanh` drive on amp off, `LP24` and `HP24`, after the EQ, and on `To Rotary` for the organ layers only. Factory programs with drive up there: 40 (amp off) and 2 (`LP24`).
- With the amp off and drive 0 (171 programs) nothing needs porting: the routine is the identity.

## Follow-ups

1. Measure the FX bus scale at the Amp module's input (a tap in the LLE FX chain); it settles section 4 for this stage and the amp models.
2. The engine's organ rotary runs inside the organ engine, ahead of the FX chain, so the EQ and this drive still sit after the rotary; the firmware runs them ahead of it.
3. The amp models also have the EQ ahead of drive and cabinet in the firmware; the engine runs it after them.
