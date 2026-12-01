# SY and SMP FIFO pace census: does `--fifo-pace 1` decide whether the sample chips sound? (OQ22, D136)

- **Checked:** 2026-12-01
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`, `target/oled/eeprom.bin`, `target/oracle/sy.bin`, `target/oracle/smp.bin`, `target/PNO/core1_sram.bin`, the factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, 11 SAMPLE and 3 piano factory programs; `tools/arm_dsp_live.py` (SY: `--poll-advance 64 --return-path --key-ticks 4000 --ns4b`; SMP: `--poll-advance 64 --piano-bind --key-ticks 1500`); `crates/nord-sharc/src/runner/live_sy.rs` (`feed_fifo`, `SyModel::pace`), `live_smp.rs`, `bin/sharc_live.rs` (`--fifo-pace`); golden harness `crates/nord-lle/src/golden/fw.rs` and, from the branches of the open PRs #783 and #784 (`feat/golden-enable-sy-smp`, read only), `scenario.rs`. Earlier notes: [sy-fifo-bias-census-rerun](sy-fifo-bias-census-rerun.md) (D224), [smp-interrupt-rate](smp-interrupt-rate.md) (D211), D205, [sy-live-chip](sy-live-chip.md) (D153), [program-ranking](program-ranking.md) s3.
- **Question:** the SY chip is silent in the LLE harness unless `--fifo-pace 1` is set. Should the SY and SMP chips pace the ARM message pairs by default, and what does the pace change?

Tags follow `.agents/rules/provenance-in-code.md`. Numbers only: no firmware, sample or audio content is committed.

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| SY, 10 SAMPLE programs, chip `epchain`, no pace | **6 of 10 voice, 4 stay silent** (`lane_peak` 0.0: Acoustic Guitar, Jazz Guitar II, Finger Bass, Solo Flute) | EMPIRICAL (one run each) |
| SY, same programs, `--fifo-pace 1` | **10 of 10 voice** | EMPIRICAL |
| Pace plus `--index-bias 0x80000` against pace alone | identical `lane_peak` and `lane_rms` in all 11 programs: the bias does not change the lane | EMPIRICAL |
| Control (B3 Old Forest, no SY voice prepare, D154) | silent in all three modes, as expected | EMPIRICAL |
| SMP, 3 piano programs, `--fifo-pace 1` against none | **the unpaced tap is not silent, it is wrong**: kind `audio` in 6 of 6 runs, but on 2 of 3 programs the level is +8.1 and +7.5 dB too high and the pitch is 26 % and 17 % low (`fundamental_cycles` 0.00446 and 0.00503 against 0.00602 and 0.00605 paced); on the third the pitch is equal and the level 1.2 dB lower | EMPIRICAL (one run each); the mechanism is D205 |
| Golden `sy-key` and `smp-key` (PRs #783, #784) | the golden SY and SMP run **unpaced** (`pace` 0); with a local pace of 1 they **stay silent** (same hash `7d2d3c8684678c25`), so the pace is **not** why the golden is silent | EMPIRICAL (one run, local patch, never committed) |

Recommendation: see Implications. The proposal is decision D275, accepted by the owner 2026-12-01 and implemented (`SyModel` default pace 1; the boot-log replaying nodes opt out, see D275 "Implemented").

## 2. Census, SY chip (key 60, velocity 100, 4,000 key ticks)

Chip spec `SY:0=sy=target/oracle/sy.bin=<mode>` with `--ns4b` (the stand-in sample of D153). Modes: **off** `epchain`, **pace** `epchain+paceonly` (`--fifo-pace 1`), **bias** `epchain+paced` (`--fifo-pace 1 --index-bias 0x80000`). `lane_peak` and `lane_rms` are the SY ring lane of `--return-path`; all runs have 0 errors, `halted` false. `idle_passes` equals `passes` in every run (it does not separate the modes: it counts passes the pass runner saw no audible start, as in D224).

| Program (layers) | msgs sent | off peak / rms | pace peak / rms | bias peak / rms | passes off / pace |
|---|---|---|---|---|---|
| Acoustic Guitar (1) | 306 | **0.0 / 0.0** | 0.05394 / 0.04898 | 0.05394 / 0.04898 | 4,707 / 4,711 |
| Jazz Guitar II (1) | 306 | **0.0 / 0.0** | 0.05394 / 0.04898 | 0.05394 / 0.04898 | 4,707 / 4,711 |
| Finger Bass (1) | 306 | **0.0 / 0.0** | 0.04765 / 0.04327 | 0.04765 / 0.04327 | 4,707 / 4,711 |
| Solo Flute (1) | 306 | **0.0 / 0.0** | 0.05394 / 0.04898 | 0.05394 / 0.04898 | 4,707 / 4,711 |
| Hybrid Str Whl (2) | 329 | 0.05394 / 0.04857 | 0.05394 / 0.04900 | 0.05394 / 0.04900 | 4,713 / 4,723 |
| Mm-Oh Choir Whl (2) | 329 | 0.05394 / 0.04857 | 0.05394 / 0.04900 | 0.05394 / 0.04900 | 4,713 / 4,723 |
| Upright Bass (2) | 329 | 0.04765 / 0.04291 | 0.04765 / 0.04328 | 0.04765 / 0.04328 | 4,713 / 4,723 |
| Intense Score (3, 2 voices) | 352 | 0.05394 / 0.04858 | 0.05394 / 0.04901 | 0.05394 / 0.04901 | 4,719 / 4,735 |
| Choral Pad (3, 2 voices) | 352 | 0.05357 / 0.04825 | 0.05357 / 0.04867 | 0.05357 / 0.04867 | 4,719 / 4,735 |
| Soft Padding Whl (2, 3 prepares) | 352 | 0.05394 / 0.04857 | 0.05394 / 0.04900 | 0.05394 / 0.04900 | 4,713 / 4,729 |
| B3 Old Forest (control, 0 prepares) | 283 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 4,701 / 4,701 |

Reading:

1. The silent programs are exactly the four with **one** SAMPLE layer and 306 messages (the first four rows). The programs with 2 or 3 layers (329 and 352 messages) voice without the pace. The split follows the layer count in this sample, but the sample is 10 programs, so the rule "single layer programs need the pace" is a reading, not a proof. Single layer programs in the sample: 4 of 4 silent unpaced, 0 of 6 multi layer programs.
2. The peak is the stand-in sample of `--ns4b` (0.05394 in 8 programs, 0.04765 in two, 0.05357 in one): it says "voiced", not "right level" ([program-ranking](program-ranking.md) s3.4). The rms rises by about 1 % with the pace (more passes inside the key phase), the peak never changes.
3. The pace changes the pass count by +4 to +16 and nothing else seen in this lane. The bias changes no lane number.
4. Time: a run takes about 4 to 8 minutes of CPU when six run in parallel. The run `Acoustic Guitar` off reproduces the 2026-11-30 numbers (306 messages, 4,707 passes, lane 0.0).

## 3. Census, SMP chip (3 piano programs, key 60, 1,500 key ticks)

Chips `PNO:1` and `SMP:0=smp=target/oracle/smp.bin`, `--piano-bind`, `--poll-advance 64`. The new chip token `unpaced` drops `--fifo-pace 1`, which `tools/arm_dsp_route.py` passes by default (D205). Tap = `smp_flash.tap` of the run (the post stage ring).

| Program | mode | tap peak (dBFS) | `fundamental_cycles` | kind | messages |
|---|---|---|---|---|---|
| Astoria Grand | paced | -15.86 | 0.00602 | audio | 2,088 |
| Astoria Grand | unpaced | -7.75 | 0.00446 | audio | 2,088 |
| Felt Upright | paced | -14.86 | 0.00605 | audio | 2,088 |
| Felt Upright | unpaced | -7.36 | 0.00503 | audio | 2,088 |
| Bubbles Mk I | paced | -17.87 | 0.00603 | audio | 2,076 |
| Bubbles Mk I | unpaced | -19.11 | 0.00603 | audio | 2,076 |

Note 60 is 261.6 Hz; the paced pitch is the verified one (D205, D211: 0.00603 cycles per frame). The unpaced tap is a varying signal that a "kind" detector calls `audio`, but two of three programs have the wrong pitch and level: the runaway decode of D205. So the SMP unpaced default does not stay silent, it gives a wrong tap, which is worse for a golden digest because it looks alive.

## 4. What the pace changes mechanically

`SyModel::feed_fifo` (`live_sy.rs`) runs once per audio interrupt. It takes `n = min(queue.len(), DM(cap))` queued ARM pairs (`cap` is `DM(0x92180)` for SY1SY2, `DM(0x92419)` for SMP), runs the FIFO reset vector, writes the pairs behind it and stores the index word. With `pace = N > 0` it takes at most `N`. `sharc-live --fifo-pace N` and `SyModel::pace` default to 0, so a whole backlog up to the ISR cap enters in one interrupt. `tools/arm_dsp_route.py` passes the pace only for the SMP chip and only with the SY token `paced` or `paceonly`.

One paragraph, as a **hypothesis** for the SY (not proven here): the ARM sends the voice setup as an ordered stream (parameter words, prepare, the key and start words), and the real ARM does not deliver a backlog inside one audio interrupt. When the model hands the ISR a whole batch, the SY1SY2 consumer sees the start request and the parameter or history stores of the same voice in one interrupt; the same ordering hazard is proven for the SMP in D205 (the kill routine at `0x1C0B3E..0x1C0B5C` zeroes the voice history when the start request runs in the middle of the history stores, "burst `DIFFERENT`, pace 2 `MATCH`" in `tools/smp_voice_replay.py`). A single layer program sends 306 messages in a shorter, denser burst than a multi layer program (the extra layers add separate prepare and start groups), which is a possible reason why only the single layer programs lose the voice. Not tested: the SY consumer was not stepped message by message. What would prove it: replay `SY0.script` with `sharc-sys --msg-script` once with the whole batch and once one pair per interrupt and compare the voice records at `DM(0x9240A..0x92413 + 16 v)` after the start request.

## 5. Golden harness

`crates/nord-lle/src/golden/fw.rs` (`send_nodes`) builds `SyNode::new(name, core, model, vec![], 1)` with `model = SyModel::smp(SY_ISRS)` or `SyModel::new(SY_ISRS)`. The last argument is `every`: the node runs one pass per bus tick (`BusNode::every`); it is not a pace. The `vec![]` is the node's own scripted messages (none: the ARM posts them through `BusNode::post` into the model queue). Neither constructor sets `pace`, so the golden SY and SMP run **unpaced**, and the posted messages queue until the ISR cap.

Measurement (2026-12-01, local scratch worktree of `feat/golden-enable-sy-smp` plus a local line `model.pace = $NS4_PACE`, never committed, local v1.66 images, boot log, sample EEPROM from Acoustic Guitar, 2,500 ticks): `NS4_PACE=0` and `NS4_PACE=1` give the same `sy-key` and `smp-key` digests, `silent hash=7d2d3c8684678c25 frames=4520 peak=00000000`, for the host and for the chip. So the golden `sy-key` and `smp-key` do **not** stay silent only because of the pace. What the golden lacks compared with `arm_dsp_live` (candidates, not tested): `--poll-advance` (the fed SPI1 poll that lets the voice gate run, D143), `--return-path` and the stand-in sample bind (`--ns4b`), the `epchain` DMA model, and the key phase length. Next step for the golden: add them one at a time to a local run and see which one produces a non zero lane; do not flip the pace in the golden before that.

## Implications

- **SMP:** pace 1 is already the harness default and D205 verified it bit for bit. Leaving `sharc-live --smp` and the golden `SyModel::smp` at 0 gives a tap that looks alive and is wrong (s3). Recommendation: **flip for the SMP** (default pace 1 for the SMP preset in `sharc-live` and `SyModel::smp`), in a separate PR with the owner's OK (D136, D22).
- **SY:** 10 of 10 programs voice paced, 6 of 10 unpaced, no program got worse paced (peak equal, rms about +1 %). Recommendation: **flip for the SY too** (`SyModel::new` and `sharc-live --sy` default pace 1); this census is the measured end to end case D22 asks for on the voice start, but not on the level (the stand-in sample level is not a hardware level). The index bias stays a separate decision (#775, D274): the bias changed no lane here.
- **One thing that would change this:** a single hardware or firmware fact that the real ARM delivers more than one pair per audio interrupt on the SY path (then the pace 1 would be the wrong model, and a pace equal to the real rate would be the default). The ARM pair rate per interrupt is ASSUMED to be 1 from the SMP result (D205), not measured on the SY.
- The golden `sy-key` and `smp-key` silence has another cause (s5); flipping the pace does not unsilence it.
- `idle_passes` is not a usable voice indicator in this harness (it equals `passes` in all 33 SY runs); use `lane_peak`.

## Follow-ups

1. Proof of the SY mechanism: replay `SY0.script` batched against one pair per interrupt (s4) and compare the voice records.
2. Bisect the golden silence (poll advance, return path, sample bind, `epchain`), one at a time.
3. A wider SY run (the remaining 20 SAMPLE programs of the ranking census) before the flip PR, with a check for single layer programs.
4. New tokens, `tools/arm_dsp_route.py`: SY `paceonly`, SMP `unpaced` (tests in `tools/tests/test_arm_dsp_route.py`).

Reproduce (one program; replace the mode token with `epchain`, `epchain+paceonly` or `epchain+paced`):

```bash
C=target/fw_unpacked; M=target/oracle; B=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
uv run --with unicorn python tools/arm_dsp_live.py $C/bank0_CODE.bin $C/bank0_SRAM.bin --eeprom target/oled/eeprom.bin \
    --program "factory_programs/Program/Bank A/Acoustic Guitar.ns4p" --ns4b "$B" \
    --chip "SY:0=sy=$M/sy.bin=epchain+paceonly" --live target/release/sharc-live \
    --poll-advance 64 --return-path --key-ticks 4000 --out run.json
# SMP: --chip "PNO:1=pno=target/PNO/core1_sram.bin" --chip "SMP:0=smp=$M/smp.bin=unpaced" --piano-bind "$B" --key-ticks 1500
```
