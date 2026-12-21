# UART2 key events in the LLE: what the firmware does with them, and the velocity law it sends

Checked: 2026-12-21 (local run on OS v1.66, 3,000 ticks).

Sources: OS v1.66 images (`target/fw_unpacked/`, local only, container cut from the `.exe` at `0x79CB30`, fnv1a64 `5fd75f195e3671be` reproduced); factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (local, `.reference/`); [keybed-link](keybed-link.md) (D271), [keydown-paths](keydown-paths.md), [piano-sound-load](piano-sound-load.md), [organ-percussion-path](organ-percussion-path.md) (D284), [piano-oq20-lle-gap](piano-oq20-lle-gap.md) (branch `agy/piano-oq20-lle-velocities`); code `crates/nord-lle/src/{input,keybed}.rs`, `crates/nord-lle/src/golden/keys_inject.rs` (new). No firmware byte, table, disassembly or audio is committed (D20, D128).

Question: can a UART2 key-event model (note, on/off, velocity 1..127, time in ticks) make the firmware itself generate the key-down DSP messages, which frame does the ARM expect, and does the velocity law it sends differ from the note-injection route used today?

## 1. Result

| # | Result | Tag |
|---|---|---|
| R1 | **There is no separate keybed frame.** The only consumer of the UART2 ring is the MIDI parser `0xC008D448`; the frame is standard MIDI: 3 bytes `9n kk vv` (note on), `8n kk vv` (note off), running status accepted, note on with `vv = 0` is a note off with release velocity `0x40` ([keybed-link](keybed-link.md) F1 to F5). No scan row, two-contact timing or per-key sequence number is read from this ring. The task premise "UART2 carries the keyboard scanner MCU's frames" is **not supported by the image**: the keybed peripheral stays unidentified (OQ52). | Frame, parser and note-on-zero rule: VERIFIED (F1, F5 by `python -I tools/arm_keybed_link.py`). "No keybed frame on UART2": ASSUMED (absence of a route in the image is not proof; settles it: OQ52 capture) |
| R2 | **The UART2 key model already existed** (`input::event_midi` pushes `lle_io` note events as MIDI bytes; `keybed::PacedHost` paces them at 31250 baud). What was missing was a way to choose velocity and time per key: golden scenarios hard-code velocity 100 at `ticks / 8`. This change adds the opt-in `NS4_LLE_KEYS=NOTE:VEL:ON_TICK:OFF_TICK[:REL][,...]` (`golden/keys_inject.rs`), default off; with it unset the digests are unchanged. | Code: VERIFIED (`keys_inject::tests`, `scenario::tests::the_default_script_is_velocity_100_on_at_an_eighth_off_at_five_eighths`). Unset equals `60:100:375:1875` (hash `f4482428412d7df8` on `smp-key@3000`): EMPIRICAL, local run of s3 |
| R3 | **The firmware generates the key-down messages itself** once a sound is bound: piano `smp-key` adds **185** ARM-to-SMP posts at the key (2,101 against 1,916 with the key past the end of the run), same count at velocities 32, 64, 100, 127; organ `pno-key` adds **285** posts on PNO core 1 (30,054 against 29,769). The earlier "no key reaches the DSP messages" ([keybed-link](keybed-link.md) s1 item 3) was the unbound piano sound and the disabled zones, both fixed in the golden world (`PianoBindAtArm`, organ EEPROM), not a missing link. | EMPIRICAL (local run, exact commands in s3; not reproducible from CI) |
| R4 | **Piano velocity law of the firmware.** 40 of the 2,101 SMP posts change with velocity; the level words `DM(0x9251E)` and `DM(0x9252A)` (pass 340, floats) read, in dB re velocity 100: **-13.9 / -6.1 / 0 / +5.3** (and -14.2 / -6.4 / 0 / +5.0) at velocity 32 / 64 / 100 / 127. The other words that move are the voice stroke records (`0x9283E..0x92844`, `0x92874..0x9287A`, `0x930AE/F`) and eight small integers at `0xC0002..0xC0017` (noise-like, EMPIRICAL). | EMPIRICAL (local run, s3); meaning of each word EMPIRICAL |
| R5 | **Organ: no velocity.** At velocities 32, 64, 100, 127 the PNO core 1 post stream is byte-identical (`cmp`), so the organ key-down words carry no velocity, which matches [organ-percussion-path](organ-percussion-path.md) (D284: per-key weights and carrier, no velocity). The key itself matters: note 72 instead of 60 changes the digest and adds 6 posts. | EMPIRICAL (local run, s3) |
| R6 | **No difference against the note-injection route**: the route used by the golden harness, `arm-lle-bench` and the plugin is this same UART2 path; `NS4_LLE_PIANO_VELOCITY` named in the task does not exist on `origin/main` nor on `agy/piano-oq20-lle-velocities` (`git grep` empty). The comparison is therefore an identity (default run equals `60:100`), not a measurement of two laws. A second, independent source of velocity needs the real keybed (OQ52). | `git grep` result: VERIFIED; hash equality: EMPIRICAL (local run, s3) |

## 2. Velocity law against the native core

The firmware's ARM-side level law is a table of dB steps (`piano-dsp-path` s7, `piano-sound-load` s7: `X(velocity)` falls 170 to 0, level 0.1003 dB per step, 17 of 17 velocities reproduced for Clavinet D6). The new run shows the consequence on the SMP gain word of `Astoria Grand`: 19.1 dB between velocity 32 and 127 (-13.8 to +5.3 re 100), i.e. 0.20 dB per velocity unit over this span, steeper at the low end (7.7 dB for 32 to 64, 0.24 dB per unit; 11.4 dB for 64 to 127, 0.18 dB per unit). The native default (`VelocityTouch`, ASSUMED power laws) was calibrated to clips (D331: 0.127 dB per unit); the opt-in firmware law is `piano/velocity_level.rs`. This run does not change a default (D22, D136).

## 3. Reproduce (local; firmware and bank under `.reference/`, never committed)

Inputs, all git-ignored: OS v1.66 (`python tools/nord_os_urls.py 1.66`, unzip into an empty directory, cut the container at `0x79CB30`, length 4,037,080, fnv1a64 `5fd75f195e3671be`, into `.reference/fw_v1.66.bin`) and the factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` ([os-update-input](os-update-input.md), `AGENTS.md` "Local reference data"). Build the world directory once:

```bash
export CARGO_TARGET_DIR=target/ci1100 D=.reference/lle166
cargo +1.100.0 run --release -p nord-core --bin ns4 -- inspect .reference/fw_v1.66.bin --verify --unpack target/fw_unpacked
mkdir -p $D/arm $D/img $D/SMP target/oled
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin $D/arm/
uv run --with capstone python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out $D/img
for n in FX PNO ORG; do uv run python tools/ns4_dsp_ldr.py $(ls $D/img/dsp_image_*_$n.bin) --sram $D/$n; done
uv run python tools/ns4_dsp_raw.py $D/img/dsp_image_4_SMP.bin --sram $D/SMP/core1_sram.bin
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/oled/eeprom.bin
cp target/oled/eeprom.bin $D/arm/eeprom.bin
uv run --with unicorn python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk && cp target/bulk/boot_log.jsonl $D/
N=target/ci1100/release/ns4; B=.reference/factory.ns4b
$N backup $B --extract "Program/Bank A/Astoria Grand.ns4p" .reference/astoria.ns4p
$N backup $B --extract "Program/Bank A/B3 Old Forest.ns4p" .reference/b3.ns4p
$N backup $B --extract "Piano/Grand/Astoria Grand Lrg 6.1.npno" $D/arm/piano.npno
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin .reference/astoria.ns4p $D/arm/eeprom-piano.bin
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin .reference/b3.ns4p $D/arm/eeprom-organ.bin
```

(`ns4_dsp_images.py` and the `ns4_dsp_ldr.py` glob assume one match per chip name; run them per file if the shell expands more.) Then the sweep. `--write` refuses a set `NS4_LLE_KEYS`, so the runs use `--check` against an absent pin file (exit status 1 and a "no pin" line are expected; the digests, post counts and `--wav` posts files are written before that):

```bash
export NS4_LLE_DIR=$D
cargo +1.100.0 build --release -p nord-tools --bin lle_golden
G="target/ci1100/release/lle_golden --dir $NS4_LLE_DIR --ticks 3000 --pins /tmp/none.txt --check"
$G --scenario smp-key --wav out/def                                  # default route
for sc in smp-key pno-key; do for v in 32 64 100 127; do
  NS4_LLE_KEYS="60:$v:375:1875" $G --scenario $sc --wav out/$sc$v
done; done
NS4_LLE_KEYS="60:100:90000:90001" $G --scenario smp-key --wav out/none   # key past the run: baseline (warns)
```

Results of the local run on 2026-12-21 (`smp-key@3000`, `pno-key@3000`; the engine tick of the key is `ticks / 8` = 375, release `5 * ticks / 8` = 1,875):

| Check | Result |
|---|---|
| default `smp-key` digest, `smp` stream | `f4482428412d7df8`, equal to `NS4_LLE_KEYS=60:100:375:1875` |
| `smp-key` `smp` digest at velocity 32 / 64 / 100 / 127 | `4a12d555b6afd592` / `801dd9b869f8597e` / `f4482428412d7df8` / `edba298b84f49e0c` |
| `smp-key` SMP posts, any velocity / key past the run | 2,101 / 1,916 (difference 185) |
| `pno-key` `pno1` digest at 32 / 64 / 100 / 127 | `ecfa6c440364afb1` every time; `cmp` of the four `pno-key_3000_pno1_posts.txt` files: identical |
| `pno-key` PNO core 1 posts, key / key past the run | 30,054 / 29,769 (difference 285) |
| `pno-key` with note 72 instead of 60 (velocity 100) | digest `f91b5beedfefbddd`, 30,060 posts |
| SMP gain words `DM(0x9251E)`, `DM(0x9252A)` (pass 340) re velocity 100 | -13.8 / -6.1 / 0 / +5.3 dB and -14.1 / -6.4 / 0 / +5.0 dB |
| `NS4_LLE_KEYS=60:1:1:2 ... --write` | refused with an error naming the variable |

The piano is `Astoria Grand` with `Astoria Grand Lrg 6.1.npno` (ASSUMED to be the file the program recalls); `eeprom-piano.bin` / `eeprom-organ.bin` carry the program under the names `astoria` / `b3` (the name field only).

## 4. Limits

- The piano `.npno` is `Astoria Grand Lrg 6.1` bound at the ARM (`PianoBindAtArm`, `sound_bind`); ASSUMED to be the file the program recalls. The SMP node runs with the D283 pace; the run is 3,000 ticks, one note, one run per velocity.
- Two-contact timing, release velocity from a measured key and the keyboard curve (`Edt_Sys_kMIDIVelCurve` is the MIDI-input curve) are not reachable through UART2 (R1).
- Words other than the two level words are listed, not decoded.

## Implications

- The roadmap item "key-down capture: UART2 ring consumer is not emulated" is stale for the golden harness: key events reach the DSP; what remains is the real keybed signal source (OQ52, hardware capture).
- Use `NS4_LLE_KEYS` for any velocity or timing experiment on the LLE instead of a code change.
- Piano level questions (OQ20 M2) can now be run at four velocities with the firmware's own law.

## Follow-ups

1. Decode the stroke record words of R4 and compare the SMP gain step per velocity against `piano/velocity_level.rs` (replay on `sharc-ref`).
2. Run the same four velocities with the piano `.npno` actually recalled by each program (R6 limit) and on a second piano.
3. Hardware: OQ52 capture list (keybed ribbon, DIN pin) to see whether a keybed value reaches the parser at all.
