# Live audio through the LLE engine: why SY was idle, ORG core 1, and the first non-silent key through the FX chain (`ns4-lle4`)

- **Checked:** 2026-11-28
- **Sources (local, never committed):** OS v1.66 (`Update Nord Stage 4 OS v1.66.exe`, container at `0x79CB30`, fnv1a64 `5fd75f195e3671be`) unpacked to `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`; the five DSP images (`tools/ns4_dsp_images.py`, flat SRAM by `tools/ns4_dsp_ldr.py --sram` for FX, PNO, ORG and `tools/ns4_dsp_raw.py --sram` for SY1SY2, SMP); the factory programs "B3 Old Forest" (Bank A), "B3 Chords n Solo" (Bank A), "Astoria Grand" (Bank A), "3 Vlns Mellotron" (Bank D) from `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (entries are `ZIP_STORED`, 868 B each, read by HTTP range request, the 3 GB file was not downloaded); the ARM boot message log of `tools/arm_bulk_tables.py capture` (80,815 boot messages); an EEPROM image per program (`tools/arm_screens.py boot`, `tools/arm_store.py store`, `tools/arm_program_load.build_image`). Code: `crates/nord-lle/src/load/` (`mod.rs`, `boot_log.rs`) (`parse_boot_log`, `BootLogArm`, `master_volume_message`, slot `org1`, `default_routes`), `crates/nord-sharc/src/runner/live_presets.rs` (`org1_preset`), test `crates/nord-lle/tests/live_audio.rs`. Background: [lle-engine-run](lle-engine-run.md), [arm-bulk-tables](arm-bulk-tables.md), [arm-dsp-live-link](arm-dsp-live-link.md), [arm-dsp-live-link-synth](arm-dsp-live-link-synth.md), [piano-receiver-scale](piano-receiver-scale.md), [org-dsp-map](org-dsp-map.md), [sharc-audio-bus](sharc-audio-bus.md).
- **Question:** Why does no ARM message reach comm 3 (SY) in the real boot run, what does ORG core 1 need to run, and can a key through ARM0, the tone chip and the installed FX chain give a non-silent, deterministic host buffer?

Tags follow `.agents/rules/provenance-in-code.md`. This note supersedes the "audio: none" result of [lle-engine-run](lle-engine-run.md) for the organ path; that note is kept as the record of the earlier run.

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Why did no message reach comm 3? | **The SY words are sent only during the ARM boot, and the Rust `Arm0` never sees the boot's DSP traffic.** The firmware's own comm objects write the boot's DSP messages to the five real EMIFA port words (`0x6200401C` FX, `0x62004014` PNO, `0x62004018` ORG, `0x6200000C` SY, `0x62000010` SMP); `Machine::install_dsp_ports` points the firmware at the fake ports only after the boot. Python census of the boot: 80,815 messages (PNO core 1 28,375, ORG 24,417 + 12,597, PNO core 2 12,597, FX 1,655 + 860, **SY 290**, SMP 24). After the boot the ARM sends SY nothing, with any of the four programs and a key: comm 3 stays at the boot's 290 (table in s4). So "no program-select or key event reaches SY" is true, and not the cause: the cause is the dropped boot | VERIFIED (census run, `arm-bulk-tables.md`; engine runs below: `(3,0)` 0 before, 290 after) |
| What does feeding the boot stream change? | Every message has a chip (`counted` 912 before, 0 after), the tone chips start from their real state, and PNO core 1 produces audio from a key (it did not before: 28,375 init words were missing) | EMPIRICAL (run) |
| How can the boot stream be had in Rust without touching `nord-arm`? | Not found inside `nord-lle`. Installing the fake ports before the boot gets 0 messages (the boot overwrites the port objects); installing them mid-boot (when the objects exist, at about 200,000 instructions) hangs the boot in the flow-control loop `0xC006CD40..0xC006CE58` (700 M instructions without reaching the main loop). Used instead: a recorded log (`parse_boot_log`, `BootLogArm`). The permanent fix is a small opt-in change in `crates/nord-arm/src/machine/sysbus.rs` (store capture of the five real port words, table `REAL_PORTS`, same grouper), not made here because that crate is outside this task's file list | EMPIRICAL (runs) |
| ORG core 1 | Runs under its own preset `org1`: entry `0x125C88` (same program as core 2), poll loop `0x125DF3` / PASS at `0x125DF7`, mailbox `DM(0xB00E1)`, boot 3,000,000, FLAG1 and the Core1 gates `0x28AC0380 = 1`, `0x3108D008 = 5`, `0x3108C06C = 0x400`, `0x3108C00C = 4`. Under the `org` preset it spins on `DM(0x3108C06C)` (732,904 reads in 2,000,000 steps) because that gate is missing. Idle pass 4,265 steps (20 of 20 passes back in the poll loop; `--irq 15:1` 4,276 steps). In the engine it receives 13,497 messages (boot + load), no fault | VERIFIED (`sharc-sys` runs, `org-dsp-map.md` s2: 4,264 to 4,265 steps; engine run) |
| Missing trigger for FX output | The FX Core1 master level word `DM(0xB6518)` is 0 in the image and only the ARM's volume event writes it ([piano-receiver-scale](piano-receiver-scale.md), `tools/arm_master_level.py`). The engine has no volume knob, so the test injects the ARM's own message `(path 2, comm 0, 0x282D9460, (v/127)^2)` (`master_volume_message`). Before it, FX1 output words are exactly `-0.0` for any input | VERIFIED (record 2 of table `0xC0549E28`; run: master word `0` then `1.0`, output `-0.0` then non-zero) |
| Key through ARM0, PNO core 1, FX1 to the host | **Non-silent and deterministic** with "B3 Old Forest" (organ plus effect): table s3. Two full runs (ARM boot included) give digest `2ce5b7b1e9b6a6fb` and bit-identical host buffers | EMPIRICAL (run), test `a_key_through_arm_dsp_and_the_fx_chain_gives_a_deterministic_non_silent_host_buffer` |
| FX Core2 | Stays silent: its stage chain is the null stub `0x1249D2` and its output pointer `DM(0xC03D7)` holds `0x0A0B00C8`, the DMA view (`0x0A00_0000` tag, `core/periph/ringdma.rs`) of its local `DM(0xB00C8)`, which reads 0. Not solved | EMPIRICAL (run), cause open |
| SY and SMP voices | **Not reached.** SY is addressed (290 words) and runs; it produces exact zero because the ARM never starts a sample voice: no program tried makes it (the sample and piano library is read through the FAT/NAND storage, which `Arm0` does not model, [arm-bulk-tables](arm-bulk-tables.md) s2) | EMPIRICAL (runs) |
| `ns4-36hw` gaps | Not hit in any run (no fault, no unmodelled-access abort); left open | VERIFIED (runs without fault) |

## 2. Why SY was idle (the evidence)

| Run | EEPROM program | `(3,0)` SY messages | `counted` (no chip) |
|---|---|---|---|
| `lle_engine_run`, no boot stream (before) | factory default | 0 | 912 (ORG core 1) |
| same, Smooth Lead (synth only) | recalled | 0 | 912 |
| with the boot stream (after) | B3 Old Forest | 290 | 0 |
| with the boot stream | B3 Chords n Solo | 290 | 0 |
| with the boot stream | Astoria Grand (piano) | 290 | 0 |
| with the boot stream | 3 Vlns Mellotron (sample synth) | 290 | 0 |

The SMP count is 1,540 in every "after" run = 24 boot + 1,516 post-boot; SY has no post-boot share. ORG core 1 and PNO core 2 each get 13,497 to 13,530 (boot 12,597 + load).

## 3. Per-bus levels (B3 Old Forest, key 60 velocity 100 on at ARM tick 2,000, off at 5,000, 6,000 ticks)

Peak and RMS over all 10,852 DSP frames of the run (the key sounds for about 4,000 of them). `first` is the first bus tick with a non-zero sample (bus ticks run 0.904 per ARM tick).

| Bus (node output) | Peak | RMS | First non-zero tick |
|---|---|---|---|
| pno1 (PNO core 1, organ lane `2:0`) | 0.099016 | 0.040232 | 1,809 |
| pno2, org1, org2 | 0 | 0 | none |
| sy, smp | 0 | 0 | none |
| fx1 (master words `DM(0xC04D8..)`) | 0.014963 | 0.006065 | 1,810 |
| fx2 | 0 | 0 | none |
| **host** (fx1 + fx2) | **0.014963** | **0.006065** (7,230 non-zero frames) | |

fx1 peak over pno1 peak is 0.151, below the 0.1866 input-stage gain of [piano-receiver-scale](piano-receiver-scale.md) because the master stage fades in over about 2,000 passes and the key starts early in the run (EMPIRICAL; a 24,000-tick run of the same image reached peak 0.0206 for an input peak 0.1358, ratio 0.152, with the key later). No non-finite sample on any bus.

Control runs (same code, same events, 6,000 ticks):

| Program | pno1 peak | fx1 peak | host | Reading |
|---|---|---|---|---|
| B3 Old Forest (organ, reverb on) | 0.099016 | 0.014963 | 0.014963 | the signal passes |
| B3 Chords n Solo (organ, no effect enabled) | 0.069128 | 0 (`-0.0`) | 0 | FX1 stage 0 is the null stub with gain 0 (`DM(0xB62D2/3) = -0.01 / -0.5`, read as gain 0 by the law of [fx-oracle-live](fx-oracle-live.md) s2, ASSUMED): without an enabled effect the chain outputs nothing here |
| Astoria Grand (piano) | 0 | 0 | 0 | piano voices need the SMP chip and the piano file; not reached |
| 3 Vlns Mellotron (sample synth) | 0 | 0 | 0 | SY voice start never sent |

The B3 Chords n Solo peak is of the order of the Python live link of [arm-dsp-live-link](arm-dsp-live-link.md) (lane `2:0` peak 0.074589 for the same program, key held to pass 2,170); the runs differ in key length and timing, so this is a plausibility check, not an equality claim.

## 4. What is not claimed

* No audio from SY1SY2, SMP, PNO core 2, ORG core 1 or ORG core 2 (all exact zero in every run).
* The FX topology is still ASSUMED (`default_routes`): sources into FX1, FX1 into FX2, **FX1 and FX2 to the host**. The old default sent only FX2 to the host, which is silent, so the host could never be audible; the FX1 tap is EMPIRICAL (FX1 carries the dry signal), whether it is the board's final output is not known.
* The boot log comes from the Python harness (unicorn), not from `Arm0`; the Rust boot gives the same instruction count but its DSP traffic is not captured. Message order inside the first tick is the log order, not the interleaving with the boot.
* The volume event is injected, not produced by a panel event (`Arm0` models no panel).
* **Program match:** the boot log was captured by the Python harness with the default "Studio Grand" EEPROM, while the engine boots `Arm0` with the EEPROM of the program under test. The boot's DSP initialisation is taken to be program independent (the recall comes after it); not checked by comparing two logs.
* **Double route:** `default_routes` sends FX1 to FX2 and to the host. While FX2 is silent this is harmless; once FX2 carries signal the host would get FX1's share through both paths (ASSUMED wiring, see the follow-ups).
* **Other tiers:** `org1` is in `SLOTS`, so the tiered chip builder builds it too; nothing here runs `org1` on a non-baseline tier.
* **Control run:** the same events without the NoteOn/NoteOff give exact zero on pno1, fx1 and the host (the test asserts it), so the sound comes from the key, not from the boot stream or the volume event alone.
* `lle_engine_run` is unchanged: it still boots `Arm0` without the boot stream, so its output stays all zero; the test above is the reproducer.
* Wall time: about 16 s for a 6,000-tick run on a 4 core container (about 60x slower than real time).

## 5. Reproduce (all local, nothing committed)

```bash
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out .reference/dsp
for p in "0_FX FX" "1_PNO PNO" "2_ORG ORG"; do set -- $p; python tools/ns4_dsp_ldr.py .reference/dsp/dsp_image_$1.bin --sram .reference/img/$2; done
python tools/ns4_dsp_raw.py .reference/dsp/dsp_image_3_SY1SY2.bin --sram TMP   # file TMP -> img/SY/core1_sram.bin
python tools/ns4_dsp_raw.py .reference/dsp/dsp_image_4_SMP.bin --sram TMP      # file TMP -> img/SMP/core1_sram.bin
cp target/fw_unpacked/bank0_{CODE,SRAM}.bin .reference/img/arm/
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/oled/eeprom.bin
# EEPROM with a program: tools/arm_program_load.build_image(eeprom_blob, ns4p_bytes, name) -> .reference/img/arm/eeprom.bin
uv run --with unicorn --with capstone python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk
cp target/bulk/boot_log.jsonl .reference/img/arm/
NS4_LLE_DIR=$PWD/.reference/img cargo test --release -p nord-lle --test live_audio -- --nocapture
```

Without `NS4_LLE_DIR` (or with an incomplete directory) the test prints `SKIPPED` and passes.

## 6. B3 Old Forest fast versus exact comparison

One note was rendered through both engines: MIDI 60, velocity 100, on at 2,000 LLE ticks (0.083333 s) and off at 5,000 ticks (0.208333 s). The fast renderer ran the same event in `target/b3-events.json`; its output duration was 1.208333 s. The exact engine ran 28,800 ticks (1.200 s) using the B3 Old Forest EEPROM, the recorded boot stream, and injected master volume 127. Both WAVs are local under `target/` and are not committed.

`wav_stats` (EMPIRICAL, one render per engine):

| Metric | Fast, 48 kHz | Exact, 43,402 Hz header |
|---|---:|---:|
| Frames / duration | 58,000 / 1.208333 s | 52,084 / 1.200037 s |
| Peak | -6.998 / -5.982 dBFS L/R | -36.499 dBFS both |
| RMS | -27.942 / -26.827 dBFS L/R | -51.155 dBFS both |
| Centroid range | 381-1,386 Hz | 498 Hz |
| Band means (50-200 / 200-800 / 800-3,200 / 3,200-8,000 / 8,000-16,000 Hz) | +15.467 / +2.353 / +2.633 / -15.479 / -45.469 dB | -7.641 / -20.864 / -45.357 / -57.187 / -69.669 dB |
| L/R correlation | 0.9253 | 1.0000 |
| Zero-frame share | 6.92% | 24.62% |

The exact WAV was resampled with `tools.hw_compare_core.resample_to` to 48 kHz (32-tap Kaiser-windowed sinc, beta 8; ASSUMED filter choice, with the verified 43,402.34375 Hz frame clock). It becomes 57,601 frames. `audio_compare` compares 57,601 frames, trims 399 frames from the fast tail, and reports 8.3 ms duration difference. It finds lag -66 frames (-1.375 ms), correlation 0.6763, RMS difference -23.654 dB (exact quieter), peak difference -29.901 dB, best gain +20.257 dB, null depth -2.655 dB, mean absolute band difference 31.293 dB and worst band difference 58.497 dB at 2,519.84 Hz. Attack estimates are 1.771 ms fast and 9.229 ms exact; only the fast side has a measurable T60 (0.615 s), while the exact tail is absent from the measured window. Comparator verdict: fail, worst check `t60_diff_pct_only_in_reference`.

This is a valid non-silent comparison but not a close null. Differences are EMPIRICAL: exact output is mono and 23.7 dB lower in RMS, has a 1.4 ms alignment offset, has no measured decay tail, and has a substantially different spectrum. The test does not identify causes. The exact trace shows the organ lane on `pno1` and FX1, with FX2 silent; expected host path wiring and injected volume remain ASSUMED as in section 4. The resampler and inferred onset alignment are also ASSUMED. One run per engine; determinism and hardware parity are not claimed.

Reproduce (local files only, nothing committed; `target/b3-events.json` holds the note-on 60/100 at 2,000 ticks and note-off at 5,000 ticks for the fast renderer):

```bash
ns4 render-patch "Program/Bank A/B3 Old Forest.ns4p" --backup ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --events target/b3-events.json --wav target/b3-fast.wav
cargo run --release -p nord-tools --bin lle_engine_run -- --dir .reference/img --ticks 28800 --note-on 2000:60:100 --note-off 5000:60 --boot-log --volume 127 --wav target/b3-exact.wav
python tools/wav_stats.py target/b3-fast.wav target/b3-exact.wav
```

Measured (EMPIRICAL, one run each): fast 58,000 frames, peak -6.998 / -5.982 dBFS L/R, L/R correlation 0.9253. Exact 52,084 frames, 39,263 non-zero, peak 0.014963. `audio_compare` lag -66 frames, correlation 0.6763, RMS difference -23.654 dB, null depth -2.655 dB, worst band 58.497 dB at 2,520 Hz, verdict FAIL `t60_only_in_reference`. The 50-200 Hz band mean drifts between runs (-6.94 dB in one, -7.641 dB in the table above).

Which sections each side renders (isolation of organ-only versus full patch):

| Side | Sections |
|---|---|
| Exact | the organ lane only: ARM recalls the program, the trace shows `pno1` and FX1 carrying the organ; SMP, SY1SY2 and the other cores stay silent (section 4) |
| Fast | the full program as `ns4 render-patch` plays it: `ProgramSoundRefs` also list piano A, piano B and synth A, so those layers can contribute to the fast WAV |

So the 23.7 dB gap is not an organ-only comparison until the fast side is rendered with the piano and synth sections off. That render has not been run (follow-up). The exact side is also a 1.2 s render with the FX master fade-in still running and an injected volume (ASSUMED, section 4), which alone can lower its level.

## Implications

* The engine can now play an organ key through the real ARM boot, the real PNO core 1 and the real FX Core1 to a host buffer, deterministically. It is the first non-silent LLE render; null tests against the HLE organ become possible for this path.
* The silence of [lle-engine-run](lle-engine-run.md) came from three missing inputs, none from a chip defect: the dropped boot stream (all chips), the missing volume event (FX output) and an ORG core 1 start-up without its gates.
* A real fix for the boot stream belongs in `nord-arm` (capture the real EMIFA ports), after which `BootLogArm` and the Python log are not needed.

## Follow-ups

1. `nord-arm`: opt-in capture of the five real port words during the boot (`REAL_PORTS` above), then drop the recorded log; check that the message count equals 80,815.
2. FX stage chain (both cores): the ARM never installs it in the engine ([lle-fx-stage-install](lle-fx-stage-install.md)); find the event that starts its pump first. FX Core2: serve the DMA-view pointer `0x0A0B00C8` (read the local `DM(0xB00C8)`), find what installs its stage chain, then re-check the FX1 to FX2 and host wiring.
3. SY and SMP voices: needs the ARM storage model (factory library scan, [piano-sound-load](piano-sound-load.md)) so that a sample or piano program starts a voice; then bind the `.npno` (`LleEngine::bind_smp`) and, for SY, the flash `epchain` model.
4. A panel or knob event for the master volume instead of the injected message.
5. PNO core 2 / ORG audio: find which program makes them sound (the synth path ends in the channel record, not in lane `2:0`, [arm-dsp-live-link-synth](arm-dsp-live-link-synth.md)).
