# Amp drive 127: the port was silent, the chip is not (OQ38 a)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** FX core 2 and PNO core 1 images of OS v1.66, `sharc-fx` oracle, the factory bank `.ns4b`. Builds on [fx-type-map](fx-type-map.md), [fx-contexts](fx-contexts.md) s5.2, [sharc-float](sharc-float.md).
- **Question:** is the drive stage `0x1228CF` really silent at `kAmpDrive` 127 (kinds 1 to 6)?

## Answer: no

| Step | Fact | Tag |
|---|---|---|
| Table index | top byte of `FIX(phase) by 31`; tables A and B hold 129 entries | VERIFIED (listing, `fw_drive_tables.rs`) |
| `FIX` overflow | phase 1.0 gives `2^31`; with `ALUSAT` clear the result is all ones, so index 255 | VERIFIED (CCES measurement, [sharc-float](sharc-float.md)) |
| Mode at the call | the FX pass clears `ALUSAT` and no `BIT SET` of it is in the pass range `0x120000..0x129000` | VERIFIED for the listing |
| State | the ARM writes the target `c[-0x20]` only; the routine glides `c[-0x1F]` toward it | VERIFIED words |
| Glide from 0 to 1.0 | stalls at `0x3F7FFF94` (`1 - 6.4e-6`), types 1, 3, 5, 3,000 calls | VERIFIED (oracle) |
| State seeded at 1.0 | output peak 0, types 1, 3, 5 | VERIFIED (oracle) |
| State at `0x3F7FFF94` | output peak of the last 200 calls: 0.60 (type 1), 0.088 (type 3), 0.12 (type 5) | VERIFIED (oracle) |

The port seeded the state equal to the target when it built a stage, so a stage built at drive 127 was silent. A drive moved to 127 on a running stage was not affected. Fix: seed `min(v / 127, 0x3F7FFF94)` (`fw_amp_types.rs`, `SETTLED_MAX`). Golden vector `TWIN_MAX` and test `full_drive_sounds_like_the_oracle`.

## Factory programs

None of the 384 has an enabled amp at drive 127. The highest amp drive in the bank is 111.

## Implications

- No factory render changes. A user program or panel state that builds an amp stage at drive 127 now sounds where it was silent.

## Follow-ups

1. OQ38 b (calls per Mod 1 pass) and c (2-frame A-PAN / TREM) stay open.

## Reproduce

```bash
cargo build --release -p nord-sharc --bin sharc-fx
python tools/fx_amp_types.py golden FX/core2_sram.bin PNO/core1_sram.bin --binary target/release/sharc-fx > crates/nord-core/src/fx/tests_amp_golden.rs
```

The glide: call `0x1228CF` 3,000 times on the context of `golden_cases` with `c[-0x20] = 1.0`, `c[-0x1F] = 0`, and read `c[-0x1F]`.
