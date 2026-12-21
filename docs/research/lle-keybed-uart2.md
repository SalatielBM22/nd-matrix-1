# UART2 key events in the LLE: what the firmware does with them, and the velocity law it sends

Checked: 2026-12-21. First run local on OS v1.66, 3,000 ticks. Re-run 2026-12-21 in a cloud container (`cargo build --release`, rustc 1.97.0) on the PR branch merged with `origin/main` `82219e86` (so with the `--velocity` flag and the flash opt-in of D371): every digest and post count below reproduced (section 3).

Sources: OS v1.66 images (`target/fw_unpacked/`, local only, container cut from the `.exe` at `0x79CB30`, fnv1a64 `5fd75f195e3671be` reproduced); factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (local, `.reference/`); [keybed-link](keybed-link.md) (D271), [keydown-paths](keydown-paths.md), [piano-sound-load](piano-sound-load.md), [organ-percussion-path](organ-percussion-path.md) (D284), [piano-oq20-lle-gap](piano-oq20-lle-gap.md), [piano-oq20-lle-velocities](piano-oq20-lle-velocities.md) (M2); code `crates/nord-lle/src/{input,keybed}.rs`, `crates/nord-lle/src/golden/keys_inject.rs` (new). No firmware byte, table, disassembly or audio is committed (D20, D128).

Question: can a UART2 key-event model (note, on/off, velocity 1..127, time in ticks) make the firmware itself generate the key-down DSP messages, which frame does the ARM expect, and does the velocity law it sends differ from the note-injection route used today?

## 1. Result

| # | Result | Tag |
|---|---|---|
| R1 | **No keybed frame is read from UART2.** The only consumer of the UART2 ring is the MIDI parser `0xC008D448`; the frame is standard MIDI: 3 bytes `9n kk vv` (note on), `8n kk vv` (note off), running status accepted, note on with `vv = 0` is a note off with release velocity `0x40` ([keybed-link](keybed-link.md) F1 to F5). No scan row, two-contact timing or per-key sequence number is read from this ring. The task premise "UART2 carries the keyboard scanner MCU's frames" is **not supported by the image**: the keybed peripheral stays unidentified (OQ52). | Frame, parser and note-on-zero rule: VERIFIED (F1, F5 by `python -I tools/arm_keybed_link.py`). "No other consumer or frame anywhere in the image": ASSUMED (absence of a route in the image is not proof; settles it: OQ52 capture) |
| R2 | **The UART2 key model already existed** (`input::event_midi` pushes `lle_io` note events as MIDI bytes; `keybed::PacedHost` paces them at 31250 baud). What was missing was a way to choose velocity and time per key: golden scenarios hard-code velocity 100 at `ticks / 8`. This change adds the opt-in `NS4_LLE_KEYS=NOTE:VEL:ON_TICK:OFF_TICK[:REL][,...]` (`golden/keys_inject.rs`), default off; with it unset the digests are unchanged. | Code: VERIFIED (`keys_inject::tests`, `keys_inject::tests::the_default_script_is_velocity_100_on_at_an_eighth_off_at_five_eighths`). Unset equals `60:100:375:1875` (hash `f4482428412d7df8` on `smp-key@3000`): EMPIRICAL, local run of s3 |
| R3 | **The firmware generates the key-down messages itself** once a sound is bound: piano `smp-key` adds **185** ARM-to-SMP posts at the key (2,101 against 1,916 with the key past the end of the run), same count at velocities 32, 64, 100, 127; organ `pno-key` adds **285** posts on PNO core 1 (30,054 against 29,769). The earlier "no key reaches the DSP messages" ([keybed-link](keybed-link.md) s1 item 3) was the unbound piano sound and the disabled zones, both fixed in the golden world (`PianoBindAtArm`, organ EEPROM), not a missing link. | EMPIRICAL (run twice, exact commands in s3; needs the local firmware and bank, so not reproducible from CI) |
| R4 | **Piano key-down: what changes with velocity.** 35 to 40 of the 2,101 SMP posts differ from the velocity-100 run (velocity 32 / 64 / 127: 38 / 35 / 40). Two of them are the level words `DM(0x9251E)` and `DM(0x9252A)` (pass 340, floats); in dB re velocity 100 they read **-13.85 / -6.12 / 0 / +5.32** and **-14.15 / -6.42 / 0 / +5.02** at velocity 32 / 64 / 100 / 127, and over the sweep of section 3 they rise monotonically from velocity 1 (-23.5 dB) to 127. The two words **co-vary with velocity**; that they are the level the DSP applies is not shown here (no audio level was derived from them). The other words that change are the voice stroke records (`0x9283E..0x92844`, `0x92874..0x9287A`, `0x930AE/F`) and eight small integers at `0xC0002..0xC0017`, not decoded. | EMPIRICAL (run twice, s3; the second run reproduced all numbers to the printed digit) |
| R5 | **Organ: no velocity.** At velocities 32, 64, 100, 127 the PNO core 1 post stream is byte-identical (`cmp`), so on this note and these 3,000 ticks the organ posts do not depend on velocity, consistent with [organ-percussion-path](organ-percussion-path.md) (D284: per-key weights and carrier, no velocity). The key itself matters: note 72 instead of 60 changes the digest and adds 6 posts. | EMPIRICAL (run twice, s3) |
| R6 | **The `--velocity` flag of main and `NS4_LLE_KEYS` are the same route.** `lle_golden --scenario smp-key --velocity 32` and `--velocity 127` give `smp` digests `4a12d555b6afd592` and `edba298b84f49e0c`, equal to `NS4_LLE_KEYS=60:32:375:1875` and `60:127:375:1875`. Both feed the firmware the same UART2 MIDI bytes, so the equality shows the two options agree, not that two independent velocity laws agree. When both are given, the keys win and `run_engine` prints a warning (`keys_inject::velocity_warning`, tested). `NS4_LLE_PIANO_VELOCITY` named in the original task is not in the tree (`git grep` empty). A velocity source independent of this path needs the real keybed (OQ52). | `git grep` result: VERIFIED; digest equality: EMPIRICAL (run, s3) |

## 2. Velocity law against the native core

[piano-sound-load](piano-sound-load.md) s7 and [velocity_level.rs](../../crates/nord-core/src/piano/velocity_level.rs) describe the ARM-side velocity attenuation `X(velocity)`. This run adds one observable on the LLE: the two SMP level words of `Astoria Grand`, note 60. Over velocity 32 to 127 they span 19.17 dB, mean 0.20 dB per velocity unit (steps between sweep points range from 0.14 to 0.38 dB per unit; the words are not a straight line in dB).

[piano-oq20-lle-velocities](piano-oq20-lle-velocities.md) (M2) measures the held RMS of the LLE audio on the same sound at the same velocities: 0.24 dB per unit. The two numbers differ (0.20 against 0.24), so the level words alone do **not** account for the audio slope; the stroke record words that also change with velocity (R4) are the candidates, not tested. This run changes no default (D22, D136) and makes no claim about the native `VelocityTouch` law.

## 3. Reproduce (local; firmware and bank under `.reference/`, never committed)

Inputs, all git-ignored: OS v1.66 (`python tools/nord_os_urls.py 1.66`, unzip into an empty directory, cut the container at `0x79CB30`, length 4,037,080, fnv1a64 `5fd75f195e3671be`, into `.reference/fw_v1.66.bin`) and the factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` ([os-update-input](os-update-input.md), `AGENTS.md` "Local reference data"). Build the world directory once:

```bash
export D=.reference/lle166
cargo run --release -p nord-core --bin ns4 -- inspect .reference/fw_v1.66.bin --verify --unpack target/fw_unpacked
mkdir -p $D/arm $D/img $D/SMP target/oled
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin $D/arm/
uv run --with capstone python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out $D/img
for n in FX PNO ORG; do uv run python tools/ns4_dsp_ldr.py $(ls $D/img/dsp_image_*_$n.bin) --sram $D/$n; done
uv run python tools/ns4_dsp_raw.py $D/img/dsp_image_4_SMP.bin --sram $D/SMP/core1_sram.bin
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/oled/eeprom.bin
cp target/oled/eeprom.bin $D/arm/eeprom.bin
uv run --with unicorn python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk && cp target/bulk/boot_log.jsonl $D/
N=target/release/ns4; B=.reference/factory.ns4b
$N backup $B --extract "Program/Bank A/Astoria Grand.ns4p" .reference/astoria.ns4p
$N backup $B --extract "Program/Bank A/B3 Old Forest.ns4p" .reference/b3.ns4p
$N backup $B --extract "Piano/Grand/Astoria Grand Lrg 6.1.npno" $D/arm/piano.npno
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin .reference/astoria.ns4p $D/arm/eeprom-piano.bin
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin .reference/b3.ns4p $D/arm/eeprom-organ.bin
```

(`ns4_dsp_images.py` and the `ns4_dsp_ldr.py` glob assume one match per chip name; run them per file if the shell expands more.) Then the sweep. `--write` refuses a set `NS4_LLE_KEYS`, so the runs use `--check` against an absent pin file (exit status 1 and a "no pin" line are expected; the digests, post counts and `--wav` posts files are written before that):

```bash
export NS4_LLE_DIR=$D
cargo build --release -p nord-tools --bin lle_golden
G="target/release/lle_golden --dir $NS4_LLE_DIR --ticks 3000 --pins /tmp/none.txt --check"
$G --scenario smp-key --wav out/def                                  # default route
for sc in smp-key pno-key; do for v in 32 64 100 127; do
  NS4_LLE_KEYS="60:$v:375:1875" $G --scenario $sc --wav out/$sc$v
done; done
NS4_LLE_KEYS="60:100:90000:90001" $G --scenario smp-key --wav out/none   # key past the run: baseline (warns)
for v in 1 16 48 80 112; do NS4_LLE_KEYS="60:$v:375:1875" $G --scenario smp-key --wav out/smp-key$v; done
$G --scenario smp-key --velocity 32 --wav out/flag32                 # main's flag: same digest as 60:32
NS4_LLE_KEYS="72:100:375:1875" $G --scenario pno-key --wav out/n72     # another note
NS4_LLE_KEYS="60:100:90000:90001" $G --scenario pno-key --wav out/pnone  # organ baseline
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
| SMP gain words `DM(0x9251E)` (pass 340) re velocity 100, dB, velocity 1 / 16 / 32 / 48 / 64 / 80 / 100 / 112 / 127 | -23.48 / -19.87 / -13.85 / -9.83 / -6.12 / -2.91 / 0 / +2.91 / +5.32 |
| same, `DM(0x9252A)` | -23.78 / -20.17 / -14.15 / -9.13 / -6.42 / -4.11 / 0 / +2.71 / +5.02 |
| `smp-key --velocity 32` / `127` (main's flag) | digests `4a12d555b6afd592` / `edba298b84f49e0c`, equal to the `NS4_LLE_KEYS` runs |
| `NS4_LLE_KEYS=60:1:1:2 ... --write` | refused with an error naming the variable (`golden::cli::tests::write_is_refused_while_a_key_script_is_set_and_check_is_not`, which fails if the refusal is removed) |

The piano is `Astoria Grand` with `Astoria Grand Lrg 6.1.npno` (ASSUMED to be the file the program recalls); `eeprom-piano.bin` / `eeprom-organ.bin` carry the program under the names `astoria` / `b3` (the name field only).

## 4. Limits

- The piano `.npno` is `Astoria Grand Lrg 6.1` bound at the ARM (`PianoBindAtArm`, `sound_bind`); ASSUMED to be the file the program recalls. The SMP node runs with the D283 pace; the run is 3,000 ticks, one note, one run per velocity.
- Two-contact timing, release velocity from a measured key and the keyboard curve (`Edt_Sys_kMIDIVelCurve` is the MIDI-input curve) are not reachable through UART2 (R1).
- Words other than the two level words are listed, not decoded.
- Not measurable here: the real keybed signal (OQ52), any hardware capture, and the keyboard velocity curve before the MIDI parser. The values are the LLE's, not the keyboard's.
- The `smp-key` pins on `origin/main` were not re-checked against this branch here beyond the default digest `f4482428412d7df8` (equal to the value in this section). The flash opt-in of D371 (`NS4_LLE_FLASH_IMAGE`) was not run together with `NS4_LLE_KEYS`: the two read separate inputs (the key script replaces note events in `run_engine`, the flash backing serves sample reads), and no test crosses them.

## Implications

- The roadmap item "key-down capture: UART2 ring consumer is not emulated" is stale for the golden harness: key events reach the DSP; what remains is the real keybed signal source (OQ52, hardware capture).
- Use `NS4_LLE_KEYS` for any velocity or timing experiment on the LLE instead of a code change.
- Piano velocity questions (OQ20) can be run at any velocity on the LLE with `NS4_LLE_KEYS` (or main's `--velocity`).

## Follow-ups

1. Decode the stroke record words of R4 and test whether they close the 0.20 against 0.24 dB per unit gap of section 2 (replay on `sharc-ref`).
2. Run the same four velocities with the piano `.npno` actually recalled by each program (R6 limit) and on a second piano.
3. Hardware: OQ52 capture list (keybed ribbon, DIN pin) to see whether a keybed value reaches the parser at all.
