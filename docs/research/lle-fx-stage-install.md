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

Third round (who calls the pump callback): `0xC022D96C` is entered from the UI task loop `0xC00A0248..0xC00A03F8` through `bl 0xC0052AA4` (`lr = 0xC00A03F8`) while the loop runs; in 4,000 ticks the loop ran 3,970 times but the callback was entered only 6 times, all early. `0xC0052AA4 (ring)` is **not a queue that setters push to**: it is a round-robin dispatcher over a table of function pointers (`[ring]` index, `[ring+4]` mask `0x1FF`, entries from `ring + 0xC`; ring at `0x9003DA00` here), one `bx` per call, run each time the 64-bit system time changes. The 512 entries are fixed: mostly `0x800002A8` and every fourth slot one of two thunks (`0xC009B864`, `0xC009B8A8`: `ldr r0, [global]; b 0xC0278938 / 0xC0278940`, i.e. signal an RTOS object), so it is a time-slot schedule that wakes tasks. The pump's list objects are therefore processed when its task is woken, not when a setter queues work. VERIFIED (ring dump at tick 4,000, listing, hit counts); which object the thunks signal, and whether the pump task is among them, is not traced. The earlier idea "something must push the pump onto a ring" is withdrawn.

Fourth round (is it a timer?): no. The two thunk slots run the RAM-resident timer services of `bank0_SRAM` (`0x8000030C` periodic table of 21 entries `{period, deadline, arg, fn, mode}` with periods 96 to 24,000 ticks, `0x800002AC` one-shot queue, current time at `0x80001DC0`), and **none of the 21 timer callbacks is the pump** (the table holds, among others, `0xC02090F4` period 240 with arg `0x9116E640` and `0xC007A79C` period 2,400). The pump callback entry count is **6 after 4,000 ticks and still 6 after 12,000 ticks** (56 pump runs both times), so it does not run periodically. It is entered from the UI loop (`lr = 0xC00A03F8`, 3 lists per round, 2 rounds), i.e. as a subscriber of an event on the UI task queue (`blx` at `0xC00A035C`, [arm-oled-render](arm-oled-render.md) s15, `tools/arm_events.py`), and only two such events come in the first 4,000 ticks. VERIFIED (hit counts at two run lengths, table dump). So the missing input is an **event post**: something on hardware posts the event that the pump lists subscribe to, and sets the request on the FX tasks, each time a program or effect changes; the recall in `Arm0` posts neither after the boot.

Open after four rounds: which tag the three pump list objects (`0x9118BB90`, `0x91187810`, `0x9116E3B0`) subscribe to, who posts it (the handler `0xC0113758` posts `0x6C` / `0x6D` through `0xC00D04D0`), and what sets the request (state 4, flag bit 1) on the tasks. Both may need a panel or edit event that `Arm0` does not model.

Fifth round (is the pump on the one-shot queue?): the ring holds only the no-op `0x800002A8` (321 slots) and the two thunks `0xC009B864` (64) and `0xC009B8A8` (127), which run the one-shot queue `0x800002AC` (queue object `0x90041A70`, count at `[Q]`, 24-byte entries, insert routine `0xC024DEE8`) and the periodic table `0x8000030C`. A store census of the queue window after the boot (4,000 ticks, `watch_registers`) shows **1,807 distinct stores, the queue is busy** (inserts by `0xC024DDCC` / `0xC024DEE8` / `0xC024DEFC`, pops by `0x800002EC`), but **none stores a pump list object** (`0x9118BB90`, `0x91187810`, `0x9116E3B0`). The two pump rounds therefore happen during the boot, before any watch can be set from `Arm0::boot`, and nothing after the boot schedules them. VERIFIED (store census). Not resolved: how a list is entered into that queue on hardware (the call that schedules a pump list after a program or effect change) and what sets the task request.

Sixth round (does the ARM wait on a DSP read-back?): no. `DspReturn` (`nord-arm`, the layer that answers the three SPI read routines from the shadow of the words the ARM sent, else 0) has a new opt-in log (`log_cap`, `ReadRec`: chip, address, count, whether every word was known, caller). With the log on after the boot, **4,000 ticks of the "B3 Old Forest" restore plus a key make 0 DSP reads**. So the install does not stall on an unanswered read-back (the candidate "the FX setup polls a DSP status word" is ruled out for the post-boot phase; reads during the boot are not hooked and not covered). VERIFIED (run, test `the_read_log_is_off_by_default_and_records_unknown_reads_when_on`). What remains is the event and request side: `Arm0` models no panel, and the UI events that start an effect are not delivered.

Seventh round (does a panel button start the install?): no button of the key matrix does. After the restore and a key (2,600 ticks) every one of the 7 strobe columns x 2 ports x 8 bits (`machine.bus.panel.press/release`, 40 ticks held, 160 ticks after) was pressed in turn, in one run: 56 combinations answered with 3 to 474 more ARM messages (so the UI reacts and sends parameter and display traffic), but **0 stage-window writes in total**. Repeating the scan and calling the three pump lists (`0xC022D96C` on `0x9118BB90`, `0x91187810`, `0x9116E3B0`) after every button gave 0 stage writes again. Encoders (strobe `0x80`) and button sequences (menu navigation, then an edit) were not tried. VERIFIED (scan run, one boot). So a single press does not make the request; a real effect edit needs a menu path (page, then encoder), which is the next experiment and a larger one (`tools/arm_menu_edit.py`, `tools/arm_events.py` hold the Python version).

## 3. Why this is not fixed here

The smallest ARM-faithful change is to deliver the trigger the firmware waits for (the event `0x6B` path, or whatever posts it on hardware), so the pump installs the stages through its own writers. Not found: the senders are not reached by any recall, program change or key in the engine, and which panel or edit event reaches them is open (the encoder and key events of `tools/arm_events.py` enter the UI task, `Arm0` models no panel).

The alternative, writing stage records from the host (`fn`, input pointer, state pointer, link, gain; [fx-oracle-live](fx-oracle-live.md) s2), is not a faithful LLE: the one-routine installs of that note (reverb type 0, CHOR) **do not** reproduce the native models, the reverb response grows to 1e38 after 1.1 s, and the amp drive routine needs the PNO lane. Installing Old Forest's amp 50, SpinBass and Spring that way would give a host buffer that is not the firmware's, so it is not done.

## 4. Harness change in this PR

`lle_golden --wav DIR` writes `<scenario>_<ticks>_<chip>_posts.txt` for **every chip with posts**, silent ones included (it was only the chips that sounded, so `fx2` had none), and lists the DM word of each post as `0x<word>` (it printed `word1=0x...` for every real line because it expected a byte address; the engine posts DM word indices). Tests: `golden::wav::tests::node_posts_carry_data_words_and_are_listed_by_word` (failed first), the existing byte-address test still passes.

## Implications

- The host buffer of the LLE cannot reflect Old Forest's amp, Mod2 or reverb until the ARM trigger of the stage install is found; the host-level core-versus-LLE numbers of [core-vs-lle-audio](core-vs-lle-audio.md) therefore stay as measured (lane against core with FX and vibrato off is the fair comparison).
- OQ38 (b) and OQ42 share this root: "find the event or call that makes the pump install".

## Follow-ups

1. Find (a) what sets the request (state 4, flag bit 1) on the tasks of the pump lists at program recall on hardware (the `0x6B` handler sets one task outside the lists; its senders, nine `mov #0x6b` sites, are not reached) and (b) which UI event tag the pump lists subscribe to and who posts it (the pump is not timer driven). Then deliver both from the golden world (opt-in) and count the stage writes of all 35 rows on both cores.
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
