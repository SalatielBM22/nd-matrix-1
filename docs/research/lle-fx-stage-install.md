# Why the LLE FX chain stays null: the ARM never installs the 35 stages (B3 Old Forest)

- **Checked:** 2026-12-04
- **Sources (local, never committed):** OS v1.66 images in `C:/tmp/lledir5` (ARM `bank0_CODE.bin` / `bank0_SRAM.bin`, FX, PNO; `arm/eeprom-organ.bin` = "B3 Old Forest"), `lle_golden --scenario pno-key --wav` (now writes the ARM posts of every chip, silent ones too), a counting probe (`Arm0::boot`, `Hook::Count` on chosen pcs, reads of the pump objects; scratch, not committed), a static scan of `bank0_CODE.bin` with capstone (`BL` callers, literal pools). Builds on [fx-chain-install](fx-chain-install.md), [fx-mod1-pass-calls](fx-mod1-pass-calls.md) (OQ38 b), [fx-dsp-map](fx-dsp-map.md), [lle4-live-audio](lle4-live-audio.md), [core-vs-lle-audio](core-vs-lle-audio.md).
- **Question:** the host buffer of `lle_golden --scenario pno-key` is the lane times a flat 0.151 and FX Core2 is silent. What does the ARM send to the FX cores, and why does the 35-stage chain (amp, Mod2, reverb of Old Forest) stay on the null stubs?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Does the ARM write any stage record in the golden run? | **No.** `pno-key`, 3,000 ticks: FX Core1 accepts 3,506 posts, FX Core2 2,765. Posts into the stage window `DM 0xB62C0..0xB6520` (head record, group headers, 35 rows): Core1 **1** (the master volume word `0xB6518`, injected by the harness), Core2 **0**. The only routine pointers (15 values in `0x120000..0x126000`) are the Amp unit slots `DM 0xC1AA1..0xC1AC3` (pass 63, boot stream), not the chain | VERIFIED (`lle_golden --wav`, `posts` files; `python` filter of the files) |
| Is that the engine's fault? | **No, the ARM never asks.** The writers of word 0 of the stage records (`0xC021D928`, `0xC021DA80`, `0xC021DC14`) are never entered in 4,000 ticks of `Arm0` (boot, "B3 Old Forest" restore, key at tick 1,500), also not after a MIDI program change at tick 600 (8,216 more messages, still 0 stage writes). Their only callers are inside the pump `0xC021EEA0` (`BL` at `0xC021F884`, `0xC021FA1C`, `0xC021F944`, `0xC021FDE8`) | VERIFIED (hit counts, static `BL` scan) |
| What is the pump? | `0xC021EEA0 (this = 0x91176DB0 at run time)` walks a list of 26 task objects (count at `[this+0xC]`, pointers from `this+0x10`) with a per-task state `[task+0x14]` (4 request, 3, 2 install, 1 done; the pump moves a task down by one per phase), flags `[task+0x18]` and an enabled byte `[task+0x10]`. At the end of the run **all 26 tasks are idle** (`[task+0x14] = 0`, flags 0); only task 12 (the Amp layer object, `this` of `0xC021D064`) has `[task+0x10] = 1`. The loop `0xC021F168` ran 1,272 times and never found a task in state 2 | VERIFIED (memory read after the run; hit counts) |
| What puts a task into state 4? | An event handler, `0xC0113758 (this, source, event*)`: for event id `0x6B` (`0xC0114048`) it posts events `0x6C`/`0x6D` and sets the task at `[this+0xA8]` to `[task+0x10] = 1`, `[task+0x14] = 4` (`0xC0114130..0xC011413C`). That handler ran 18 times in the program-change run, **never with a stage-install event**. The senders of id `0x6B` in the image (`mov r?, #0x6b` at `0xC0108B5C`, `0xC0124670`, `0xC0158B6C`, `0xC0158B80`, `0xC0159ADC`, `0xC0159AFC`, `0xC0159D54`, `0xC01A5610`, `0xC01AB514`) are not executed in the run (the site `0xC020CC40` is a parameter default, not an event) | VERIFIED (listing, hit counts), the reading "UI or edit event" is EMPIRICAL |
| Why is FX Core2 silent? | Same cause, plus its output pointer `DM(0xC03D7) = 0x0A0B00C8` ([lle4-live-audio](lle4-live-audio.md) s1): with every stage a null stub Core2 only runs the master IIR. Not separated here: the run cannot say whether serving the DMA view would give a non-zero Core2 once stages exist | EMPIRICAL, open |

So the "null stub" is the image's initial content and the ARM code that replaces it is **never triggered by recall**: the same finding as [fx-mod1-pass-calls](fx-mod1-pass-calls.md) s1 (Python harness) and OQ42 (Leslie), now reproduced on the real `Arm0` path of the engine, with the pump decoded.

## 2. Second round: the install path works when both inputs are given (2026-12-04)

The pumps are not one object: `0xC022D96C (list)` walks a list of pump objects (`0x9116E3B0` at run time: pumps at `0x9116E250` 4 tasks, `0x9116E400` 2, `0x91172910` 26, `0x91176DB0` 26) and calls `0xC021EEA0 (pump, phase)` on each. Per-task flag bit 0 is set on three tasks of pump `0x91172910` (12, 22, 24) after the recall; bits 1 (request) and the state `[task+0x14]` are not. Three measurements (`Arm0`, 3,000 to 4,000 ticks, `call_preserving` for the injected calls):

| Experiment | Result | Tag |
|---|---|---|
| Call the handler `0xC0113758 (this = 0x9110D9E0, src, event 0x6B)` after the recall | returns normally and sets the task at `[this+0xA8]` (`0x91110610`) to state 4, enabled byte 1, flags `0xC`. That task is **in none of the four pumps**, so nothing follows (`0xC021EEA0` is not entered again) | VERIFIED |
| The pump callback `0xC022D96C` is entered only early (6 calls, 56 pump runs in the first 4,000 ticks, all before tick 2,600) | after the boot nothing schedules it: forcing task state alone changes nothing | VERIFIED (hit counts unchanged after tick 2,600) |
| Force task 12 of pump `0x91172910` to state 4 with flag bit 2 set at tick 2,600, then call `0xC022D96C (0x9116E3B0)` four times | the writers are entered (`0xC021DC14` 1, `0xC021DA80` 1) and the engine posts **`DM 0xB63EE` = 0 then `0x12356A`** to FX Core1: a routine pointer into stage 0 of the chain. First stage-window writes of the ARM seen in this project | VERIFIED (run); the forced values are a probe, not firmware behaviour |
| Run the pump callback every 50 ticks from tick 700 without forcing a task | 0 stage writes | VERIFIED |

So the install path itself runs in `Arm0` and reaches the DSP; what is missing is (a) the **request** (a task of a pump list in state 4 with flag bit 1 set: the recall sets only flag bit 0) and (b) a **schedule** that calls the pump again after the boot. On hardware both come from the UI and the task scheduler: the pump callback sits in a scheduler object created by `0xC0227D60` (callbacks stored at `[obj+0x30]` and `[obj+0x3C]`), whose caller after the boot is not found.

Third round (who calls the pump callback): `0xC022D96C` is entered from the UI task loop `0xC00A0248..0xC00A03F8` through `bl 0xC0052AA4` (`lr = 0xC00A03F8`). That routine pops a ring of deferred callbacks (`[ring]` index, `[ring+4]` mask, entries from `ring + 0xC`, `bx` to the entry; the ring is `[r5+0x688]`) and the loop calls it each time the 64-bit system time changes. In 4,000 ticks the loop ran 3,970 times and `0xC0052AA4` was entered 11,968 times (all callers), but the pump callback came out of the ring only 6 times, all early. So the pumps run **only when something pushes them on that ring**, and after the recall nothing does. VERIFIED (hit counts, `CaptureCall` on `0xC022D96C`). The next step is the pusher: the store into the ring (`[ring + (idx + 0xC) * 4]`) that queues `0xC022D96C` with a list pointer, and the setter that calls it when a task is flagged.

Ninth round (the FX units): no. The 12 FX unit objects (vtable `0xC02BAD68`, unit index at `+0x10`, found by a heap scan after the restore and a key, `tools/fx_clients.py`) own the effect ids the layer stores do not. The dispatch `0xC00CC4F0 (unit, 0, id, cell)` was called on **every unit** for 16 ids (Fx1/Fx2 Enable, Type, Amt; Amp Enable, Drive, TypeNew; Cmp Enable, Amt; Dly Enable, Mix; Rvb Enable, Type, Amt), each with the value written to the Q16.16 cell first and 150 ticks after: **192 dispatches (all had a value cell), 0 stage-window writes, 0 hits on `0xC021D928` / `0xC021DA80` / `0xC021DC14`**. The edits do reach the effect handlers (0 to 103 ARM messages per edit, 67 for the amp and reverb enables: parameter traffic to the DSP), so the unit path is live, but the firmware does not install a stage from it. VERIFIED (probe run, one boot).

Tenth round (encoders and buttons): no. The five known encoders (`arm_keys.ENCODER_PAIRS`: PIANO SELECT, Program dial, three Synth dials, Gray cycle held 30 ticks per state, 3 detents each way) were turned alone, then again after every one of the 56 key-matrix buttons (press 40 ticks, 2 detents each way on each encoder, 100 ticks after): 5 + 56 x 5 sequences answered with up to 13,585 ARM messages per button (menus, display), **0 stage-window writes and 0 hits on the three stage writers in total**. The effect amount knobs are not among those five encoders (no scan path for them is known), so a knob turn was not delivered. VERIFIED (probe run, one boot).

Open after ten rounds: the FX stage install is not reached by any key, encoder, program change, layer edit or FX-unit edit that `Arm0` can deliver. What remains untested is the analog knob path (ADC or the scan column of the effect knobs, unknown) and the exact sender of the request that the pump-list tasks wait for.

## 3. Why this is not fixed here

The smallest ARM-faithful change is to deliver the trigger the firmware waits for (the event `0x6B` path, or whatever posts it on hardware), so the pump installs the stages through its own writers. Not found: the senders are not reached by any recall, program change or key in the engine, and which panel or edit event reaches them is open (the encoder and key events of `tools/arm_events.py` enter the UI task, `Arm0` models no panel).

The alternative, writing stage records from the host (`fn`, input pointer, state pointer, link, gain; [fx-oracle-live](fx-oracle-live.md) s2), is not a faithful LLE: the one-routine installs of that note (reverb type 0, CHOR) **do not** reproduce the native models, the reverb response grows to 1e38 after 1.1 s, and the amp drive routine needs the PNO lane. Installing Old Forest's amp 50, SpinBass and Spring that way would give a host buffer that is not the firmware's, so it is not done.

## 4. Harness change in this PR

`lle_golden --wav DIR` writes `<scenario>_<ticks>_<chip>_posts.txt` for **every chip with posts**, silent ones included (it was only the chips that sounded, so `fx2` had none), and lists the DM word of each post as `0x<word>` (it printed `word1=0x...` for every real line because it expected a byte address; the engine posts DM word indices). Tests: `golden::wav::tests::node_posts_carry_data_words_and_are_listed_by_word` (failed first), the existing byte-address test still passes.

## Implications

- The host buffer of the LLE cannot reflect Old Forest's amp, Mod2 or reverb until the ARM trigger of the stage install is found; the host-level core-versus-LLE numbers of [core-vs-lle-audio](core-vs-lle-audio.md) therefore stay as measured (lane against core with FX and vibrato off is the fair comparison).
- OQ38 (b) and OQ42 share this root: "find the event or call that makes the pump install".

## Follow-ups

1. Find (a) what sets the request (state 4, flag bit 1) on the tasks of the pump lists at program recall on hardware (the `0x6B` handler sets one task outside the lists; its senders, nine `mov #0x6b` sites, are not reached) and (b) who calls the scheduler object's callback `0xC022D96C` after the boot. Then deliver both from the golden world (opt-in) and count the stage writes of all 35 rows on both cores.
2. If the stage writes appear, re-run `lle_golden --wav`, check that `fx1` / `fx2` leave the flat 0.151, add the host-level numbers to [core-vs-lle-audio](core-vs-lle-audio.md), and check that Core2 stays silent or not with its output pointer.
3. A permanent `Hook::Count` census tool (`lle_engine_run --count-pc`) would replace the scratch probe used here.

## Reproduce

```bash
export NS4_LLE_DIR=C:/tmp/lledir5 CARGO_TARGET_DIR=C:/tmp/gold_target
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --scenario pno-key --ticks 3000 \
  --pins C:/tmp/fxchain/pins.txt --write --wav C:/tmp/fxchain
# stage window posts: every line of *_fx1_posts.txt / *_fx2_posts.txt whose DM word is in 0xB62C0..0xB6520
```

The pc counts use a scratch probe: `Arm0::boot(code, sram, eeprom-organ)`, `machine.add_hook(pc, Hook::Count)` for the pcs above, 4,000 `tick()` calls with `midi(&[0x90, 60, 100])` at tick 1,500 (and `midi(&[0xC0, 5])` at tick 600 for the program-change run), then `machine.hit_counts` and a read of the 26 task objects at `this + 0x10 + 4 k`.
