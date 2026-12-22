# Serving the sound library to the Rust ARM: the piano sound binds, the render is still silent

- **Checked:** 2026-11-29 (branch on top of PR #742, OS v1.66)
- **Sources (local, never committed):** the inputs of [a52-end-to-end](a52-end-to-end.md) plus `Piano/Clavinet/Clavinet D6  6.1.npno` from the factory backup. Code: `nord-arm` `machine/library.rs`, `Hook::LibraryRead/LibraryLookup/GpioReady/StatusReady`, `nord_lle::sound_bind`, `arm_sound_probe --npno`, `lle_engine_run --library`. Background: [piano-sound-load](piano-sound-load.md), [a52-end-to-end](a52-end-to-end.md).
- **Question:** If the ARM is given the library file the way the Python harness gives it, does the piano sound bind, does a note reach the voice, and does A:52 become audible in the exact LLE?

## 1. Answer

> **Superseded in part by [section 6](#6-diagnosis-the-smp-output-stays-zero-until-its-post-stage-words-are-10-oq50-d235).** The silence reported here is the configuration "bind at tick 0, no SMP post-stage write" (config A of section 6). Section 6 shows that writing the SMP post-stage words alone makes the first note audible and that bind timing does not matter, so the readings below that locate the break in the library, the bind or the chip's decode are not supported. The measured values stay as measurements.

| Step | Result | Tag |
|---|---|---|
| Serve the file (native `LibraryStub`), load op 1 for entry 1 | status 0; pool: 1 loaded (id 1), 119 unloaded | EMPIRICAL (`arm_sound_probe`) |
| `select(core, 1, 0)` `0xC00AAA58` | returns 0; binder `0xC00A3988` called once; `[core+4]` = `0x9090FB10` (**bound**) | EMPIRICAL |
| Note 60 at tick 1000, DSP serial link modelled ready | key path DSP post `0xC00B6948` 2 calls (0 without the note), voice allocation `0xC00B64D8` 1, piano voice start `0xC00A9274` 1; comm 4 (SMP) messages 1,524 to 1,589 in 4,000 ticks | EMPIRICAL |
| Same without the two "ready" models | the ARM sits in the DSP serial-send GPIO poll `0xC006CD60` (19 sends, each waits for its 4,800-count timeout): voice start never runs in 12,000 ticks | EMPIRICAL |
| A:52 in the exact LLE (`--boot-log --volume --library --npno`), 108,000 ticks, 567.7 s wall | host 0 of 195,312 frames non-zero; pno1 in and out 0.0; SMP got a descriptor (`descriptors 1, placed 1, rec11 Some(28271)`) and 87 more messages (1,635 against 1,548), its output first differs from 0 at tick 4,345 (before the first note at 4,800, peak prints 0.000000, so not the note); FX1 in the same | EMPIRICAL |

So **serving the library alone is not enough, but it is the right first step**: it binds the sound (what #738 and #736 saw as `[core+4]==0`) and makes the note reach voice start. The render stays silent, and the next break is behind the bind.

## 2. What was added

- `machine/library.rs`: `Library` (files by entry, kind word), `device_image`, the two hooks and a call log with return values. Serving the library globally during the boot did not bind (the pool stayed empty): the boot's lookups arrive with storage `0x901CD960` and entry 1 (`arm_sound_probe` prints the last arguments of both functions: `[901cd960, 1, ..]`), and what that storage is was not decoded. ASSUMED: it is another consumer, not the sound volume; what would confirm it is the storage object's volume field or the caller of those lookups. So the library is installed after the boot and the load op is called on a manager (what the Python flow does).
- `nord_lle::sound_bind::bind_library(machine, npno, entry, kind)`: installs the library, the two "ready" models, calls `0xC00C0444(manager, 1, entry)` and `0xC00AAA58(core, entry, 0)`. The **caller** triggers load and select; this is not what the firmware does on its own.
- `lle_engine_run --library FILE [--library-entry N]`, `arm_sound_probe --npno FILE` (renamed from `a52_chain`: it is program independent).
- The DSP-ready models (`GpioReady` replaces the polled bit by the expected level, `StatusReady` sets the voice-allocation status word) are ASSUMED: the real DSP answers at once. They are the Python `install_dsp_ready`, as hooks.

## 3. What triggers select on a recall (OQ49)

Not found. The select is not triggered in the current boot path, and the firmware's own storage lookups are not decoded.

**Callers (EMPIRICAL, reproduced).** A scan of `bank0_CODE.bin` (base `0xC0000000`) for `BL` immediates to `0xC00AAA58` finds three direct callers; indirect calls (virtual methods, function pointers) are not covered by such a scan. The loader dispatch `0xC00C0444` has no direct `BL` caller, and the binder `0xC00A3988` has one (`0xC00AAE20`, inside the select).

| Call site | Role (static, not decoded in full) | Calls in the A:52 boot |
|---|---|---:|
| `0xC00BB4D4` | object-update callback traversal | 0 |
| `0xC00BB610` | second object-update callback traversal | 0 |
| `0xC011FDF8` | per-layer program-application loop, consumes the select return | 0 |

`arm_sound_probe --dir target/a52/img --ticks 6000 --note-on 4800:60:100` (A:52 EEPROM, no served library, release build of this branch) installs `Hook::Count` at all three sites, the select entry `0xC00AAA58`, the binder and the loader dispatch: all five show 0 calls. The EEPROM program alone does not reach these callers in this harness; which event or state does is open.

**Return values of the firmware's own storage routines (EMPIRICAL, reproduced).** `Hook::Capture` records r0 at the epilogues `0xC009642C` (directory lookup `0xC0096264`) and `0xC0095004` (file read `0xC0094EA0`) while the code runs normally. Same command: 16 lookup returns and 18 read returns, **every r0 = 0**; the entry counters read 16 and 18, so no exit was missed in this run (whether each function has a single epilogue is not checked statically). The final calls carry storage `0x901CD960`, entry 1.

**What r0 = 0 means is not known.** The stub convention of the served library is `0 = served, 1 = no such entry` (`machine/library.rs` header, EMPIRICAL from the Python `LibraryStub`). By that convention 0 may mean "found", so the boot's own 16 lookups and 18 reads may have succeeded on storage that holds no sound entries, or the sound volume is simply not what they scan. The earlier statements "returns nothing" and "scans no usable sound entries" are withdrawn: the capture shows the value, not its meaning. The pool still holds 120 unloaded ids, the loader dispatch, select and binder have 0 calls, and `[core+4]` and `[core+8]` stay 0.

**Storage medium: ASSUMED.** That the factory piano files sit in mainboard Flash and are uploaded over USB is **ASSUMED** for the Nord Stage 4. The only local source, `.reference/785351857-Nord-Stage-Service-Manual-v1-1.pdf`, is the service manual of the original Nord Stage (five DSPs, BootPROM U6, OS v1.x to v2.16), not the Stage 4; OQ52 records that no Stage 4 service manual is available. Its Flash circuits U27-U34 and its USB upload description therefore do not establish the Stage 4's storage. The firmware does contain a FAT-like cluster-chain reader (static reading, not verified here).

**Missing input (stated as the open question, not a conclusion):** what the boot's storage object `0x901CD960` is, what lookup and read return for the sound volume, and which event enters the select callers. The local factory `.ns4b` is a backup container, not an image of the runtime storage.

## 4. The next break (OQ50): the note-on path against the Python flow

> **Superseded in part by [section 6](#6-diagnosis-the-smp-output-stays-zero-until-its-post-stage-words-are-10-oq50-d235).** The silence reported here is the configuration "bind at tick 0, no SMP post-stage write" (config A of section 6). Section 6 shows that writing the SMP post-stage words alone makes the first note audible and that bind timing does not matter, so the readings below that locate the break in the library, the bind or the chip's decode are not supported. The measured values stay as measurements.

Measured with `arm_sound_probe --dir IMG --ticks 4000 --note-on 1500:60:100 --npno clavinet_d6.npno --msgs-after-note 90` (logs `target/a52/probe_note_a.log` for the A:52 EEPROM and `probe_note_fac.log` for the factory EEPROM; local only). Counters and messages, EMPIRICAL:

| Item | Rust boot, library bound by `bind_library` | Python flow (`piano-sound-load.md` s3/s4, 40 ticks, kind 4) |
|---|---|---|
| Bound object `[P+0x6424]` / byte `[P+0x5EA2]` / info flag `[P+0x5F0E]` | 4 / 4 / 0 (kind branch `0xC00BCB14` reached once) | kind 4 / flag 0, same branch |
| Level method `0xC00A1EB4` (class row `0xC02A1D20`), other class `0xC00A1D5C` | 1, 0 | 2 (`x 2` for kinds 4, 7, 0xF, 0x10), never |
| Key path: slot 3 `0xC00BC7AC`, key event `0xC00BC8AC`, voice frame `0xC00AD5CC`, voice start `0xC00A9274` | 1, 1, 1, 1 | 1, 2, 2, 2 |
| Key path DSP post `0xC00B6948` (last args) | 2 calls, `[0,0,0,0]` | not listed |
| Messages caused by the note | 67 within 4 ticks (all on tick +1), **all comm 4 (SMP) path 1**; none to a PNO, ORG or SY chip | 58, SMP path 1 |
| First words | `0x90000000/0x03992772`, `0xA0000000/0`, groups of four at `0x92856`, `0x9288C`, `0x928C2`, `0x928F8` (stride `0x36`) with floats 1.0, 0, 0, 0.9793; then `0x925A6`, `0x92617`, `0x9252E..0x92530`, `0x92526` | same shapes; groups at `0x93936...` |
| Same with the factory EEPROM (no program) | same counts; 64 of the 67 messages identical, the other 3 differ in a float word (`0x3E93088C` against `0x3E800000` at `0x9252A`, `0x3E6411F0` against `0x3E800000` at `0x9252D` and `0x9284B`: program dependent) | |

Findings:

1. **There is no PNO key word to find on this path.** The piano note in both flows is sent to the SMP chip only. The "key-flag and weight words of PNO core 1" of [pno-full-pass](pno-full-pass.md) are the organ voice engine's weight sender `0xC0224468`; it is not part of the sample piano path. My earlier expectation (PNO core 1 must receive key words) was wrong for a Clavinet program, and the PNO chips staying at exactly 0.0 is expected here. Whether `White Grand XL` (piano B, not bound here) uses PNO is open.
2. **The note-on path matches the Python flow in kind and branch** (same kind test, same flag, same message shapes). It differs in three measured ways: the key event, voice frame, voice start and level method run once instead of twice; the voice records sit at `0x92856` instead of `0x93936` (`0x10E0` lower); 67 instead of 58 messages (the Python table is from a differently settled state and the default program). Neither the counts nor the address depend on the EEPROM program (factory and A:52 give the same). Not decided: whether the second run in Python is the second layer (`[core+8]` is 0 here, only layer 0 is bound), or a second note event of the harness.
3. **The silence is therefore further down: the SMP chip.** It gets the voice descriptor and the 67 messages and its output first differs from 0 at tick 4,345, before the first note (section 1), so the SMP output is not the note. Section 5 follows the SMP chip.

## 5. OQ50 follow-up: SMP voice record, second select, ready hooks

> **Superseded in part by [section 6](#6-diagnosis-the-smp-output-stays-zero-until-its-post-stage-words-are-10-oq50-d235).** The silence reported here is the configuration "bind at tick 0, no SMP post-stage write" (config A of section 6). Section 6 shows that writing the SMP post-stage words alone makes the first note audible and that bind timing does not matter, so the readings below that locate the break in the library, the bind or the chip's decode are not supported. The measured values stay as measurements.

Tooling added with this section: `lle_engine_run --trace-smp-voice` (watches the SMP DM window `0x92856`, 0x200 words, capped at 4,096 hits per direction), `--library-second FILE [--library-entry-second N]` (second `select(core, id, 1)`), `--no-dsp-ready` (omits the harness `GpioReady` / `StatusReady` hooks, ASSUMED responses), and `arm_sound_probe --second-npno`. A unit test now proves the select argument reaches the method (the fixture select stores r2 at `[core+8]`); that says nothing about what the firmware does with it.

**Trace, with and without the note** (EMPIRICAL, re-measured for this document; A:52 EEPROM image, `clavinet_d6.npno` bound and served to the SMP, `--boot-log` + `--volume 127`, 6,000 ticks, one run each; the only difference is `--note-on 4800:60:100`):

```bash
lle_engine_run --dir target/a52/img --ticks 6000 --runs 1 --boot-log target/bulk/boot_log.jsonl --volume 127 \
  --library clavinet_d6.npno --npno clavinet_d6.npno --trace-smp-voice [--note-on 4800:60:100]
```

| Observation | With note | Without note |
|---|---|---|
| Read trace | 4,096 captured (cap), 164 distinct pairs, 27 reads at PC `0x1c06b6` -> `0x92856` | identical 164 distinct pairs and counts |
| Write trace | 4,096 captured (cap), first pairs write 0 | identical |
| Descriptor snapshot at `0x92856` | `3f800000 3e93088c 3f800000 3f800000 3f800000 70000000 70000000 00000000` | all-zero head, tail `3f800000 0ccccccc 73333333 00000000` |
| Sample flash bank reads | `{0x4000000: 3, 0xc000000: 2,688}` | none |
| EP words in / out | 2,688 / 189 | 0 / 0 |
| Host frames non-zero | 0 of 10,852 | 0 of 10,852 |

Reading: the 27 reads at PC `0x1c06b6` are **not** note-attributed (the SMP polls its voice records every pass, with or without a key). The note does change the record contents and makes the chip read sample words and emit EP words, so the chip consumes the note's descriptor and sample data while the host output stays zero in this window. The trace is a capped sample: counts above 4,096 are not claimed. The note was sent 1,200 ticks before the end of the run, so a longer run could differ.

**Claims first made without a command.** A second `select(core, id, 1)`, the PR #752 timer constants and the removal of the ready hooks are measured in section 6 (commands there), except the PR #752 constants, which stay ASSUMED (no patch is recorded).

The OQ50 cause stays open: descriptors and sample words reach the SMP, the host stays silent in this window, and the firmware-valid way to bind a second layer is unknown.

## 6. Diagnosis: the SMP output stays zero until its post-stage words are 1.0 (OQ50, D235)

Re-measured for this document with the code of this PR (EMPIRICAL, one run per row; A:52 `img` EEPROM, whose sha1 `5f6ab75dc3...` equals an EEPROM rebuilt with `arm_program_load.build_image(factory_eeprom, stereo_wah_clav.ns4p, "Stereo Wah Clav")`, so the recalled program is the right one; Clavinet D6 bound as layer A; 7,000 ticks; note 60 on at tick 4,800, off at 6,500; `--boot-log` and `--volume 127`). `target/a52/img` is the A:52 image directory built by the IMG recipe in [a52-end-to-end](a52-end-to-end.md) section 2 (all local, git-ignored); `target/bulk/boot_log.jsonl` is the boot stream of `python tools/arm_bulk_tables.py capture` ([arm-bulk-tables](arm-bulk-tables.md)); `clavinet_d6.npno` is the Clavinet D6 file from the local factory bank, read at run time (D20). Gate write = the six words `0x9403E`, `0x94040`, `0x94042`, `0x94044`, `0x94046`, `0x94048` set to `1.0` at tick 4,000 with `--dsp-message 4000:1:4:WORD:0x3f800000`.

```bash
lle_engine_run --dir target/a52/img --ticks 7000 --runs 1 --note-on 4800:60:100 --note-off 6500:60 \
  --boot-log target/bulk/boot_log.jsonl --volume 127 --library clavinet_d6.npno --npno clavinet_d6.npno \
  --library-bind-after {0|900} [six --dsp-message words]
```

| Config | Bind tick | Gate write | SMP out peak | FX1 out peak | Non-zero host frames |
|---|---:|---|---:|---:|---:|
| A | 0 | no | 0 | 0 | 343 (peak below 5e-7, prints 0.000000) |
| B | 900 | no | 0 | 0 | 3,178 (peak below 5e-7) |
| C | 900 | yes | 0.094947 | 0.094610 | 3,895 (host peak 0.094610) |
| D | 0 | yes | 0.094947 | 0.094610 | 3,895 (identical to C) |

SMP refill is `descriptors 1, placed 1, rec11 28271` in all four rows, so the descriptor and page placement already happen with the bind at tick 0. Reading: **the gate-word write alone gives audible output; the bind timing makes no audible difference** (A against B differ only in sub-5e-7 residue). The earlier narrative "stale EEPROM, early bind" is withdrawn: the EEPROM was already correct and the bind timing is irrelevant. With `--no-dsp-ready` on config C the refill places no descriptor and everything stays zero (0 of 12,660 host frames, `SMP refill: descriptors 0`), so the harness's ASSUMED ready hooks are needed to reach this state; they do not by themselves explain the silence.

**What closes the words.** `arm_sound_probe --dir target/a52/img --ticks 6000 --note-on 1000:60:100` captures the ARM's own writes: the generic DSP store helper `0xC001FFE4` writes `0.0` to `0x9403E`, `0x94042`, `0x94046` and `0x9404A`, called from `0xC00ABBF8`, `0xC00ABC08`, `0xC00ABC18` and `0xC00ABBE8`, inside the dispatcher `0xC00ABA1C` that `0xC00A03F4` calls; four dispatch objects with states `0x18`, `0x15`, `0x12`, `0x0F` (EMPIRICAL, reproduced). This is state-transition work. Calling these words "post-stage gates" is the name of [D235](../decisions/D235-sharc-live-bus-tap-simple-tune-is-ranked-the-ring-tap-goes.md), whose open item is "which words close the post stage gate"; the exact-engine writes above are an answer for this harness and no more. [arm-organ-messages](arm-organ-messages.md) (line 257) shows that the program-edit ids `Edt_Pno_kPosStatus`, `kBank`, `kEntry`, `kVariation`, `kPedalNoise` and `kEq` also write `1.0` to `0x9403E` and `0x94046` whatever their value, so those words carry program-edit state and not only a startup reset. What a `0` means in the firmware (a disabled layer, a pending edit) is ASSUMED unknown. [OQ41](../OPEN-QUESTIONS.md) asks about the piano chain tap of the live Python path; this result is consistent with a silent SMP there but is not shown to be the same mechanism.

**Second select and the layer argument (reproduced).** `arm_sound_probe --npno clavinet_d6.npno --second-npno clavinet_d6.npno --second-entry 2` and `lle_engine_run --library-second` (same file as entry 2): `select(core, 2, 1)` returns 0 and replaces `[core+4]` with `0x90915fe0`; `[core+8]` stays 0; the key event, voice frame, voice start and allocation counters stay at 1 each. The argument is not a layer number in this firmware path. With the gate write the second select leaves the result of config C unchanged. The PR #752 timer constants were not re-run: ASSUMED unchanged.

**Partial render after the gate write (not a score; ASSUMED, not reproduced here).** The review of the earlier PR #768 reported that in a 108,000-tick run with the gate write only the first note produced a descriptor and sound, and that against the fast WAV (resampled with `tools.hw_compare_core.resample_to`) `audio_compare` gave lag -722 frames, RMS difference -18.0 dB and verdict FAIL. No command in this repository reproduces those three numbers, so they carry no weight here; they would become EMPIRICAL with a recorded 108,000-tick run and its `audio_compare` output. Only Piano A is bound; A:52 also uses White Grand XL (layer B). The bean `ns4-z0mb` criterion stays unticked: no full-patch score exists.

**Not claimed.** The gate write through `--dsp-message` is a diagnostic intervention, not firmware behaviour. Why only the first key creates a descriptor is open. The SPORT3B route and frame slot order are ASSUMED (see [lle-engine](../specs/lle-engine.md)). Programs other than A:52 were not run.

## Implications

- The "library empty" blocker of the A:52 note is closed in the sense that matters for the exact path: a served library binds; the remaining silence is further down.
- Before any real-unit claim: the "ready" models and the caller-driven select are harness choices, not firmware behaviour.

## Follow-ups

Beans: ns4-a701 (SMP, item 1), ns4-c3lg (OQ49, item 2), ns4-z0mb (A:52 scoring, item 3), ns4-o9kr (B3 Old Forest null test).

1. Continue OQ50: reproduce the gate words through normal firmware messages (not `--dsp-message`), find why only the first key creates a descriptor, and the firmware-valid second-layer bind (section 6).
2. Decode the callers of `0xC00AAA58` (OQ49) so that a program recall binds without the harness.
3. Re-render A:52 with both piano layers and every note audible, then score with `tools/wav_stats.py` and `audio_compare`.
