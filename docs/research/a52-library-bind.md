# Serving the sound library to the Rust ARM: the piano sound binds, the render is still silent

- **Checked:** 2026-11-29 (branch on top of PR #742, OS v1.66)
- **Sources (local, never committed):** the inputs of [a52-end-to-end](a52-end-to-end.md) plus `Piano/Clavinet/Clavinet D6  6.1.npno` from the factory backup. Code: `nord-arm` `machine/library.rs`, `Hook::LibraryRead/LibraryLookup/GpioReady/StatusReady`, `nord_lle::sound_bind`, `arm_sound_probe --npno`, `lle_engine_run --library`. Background: [piano-sound-load](piano-sound-load.md), [a52-end-to-end](a52-end-to-end.md).
- **Question:** If the ARM is given the library file the way the Python harness gives it, does the piano sound bind, does a note reach the voice, and does A:52 become audible in the exact LLE?

## 1. Answer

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

Not found. In the Rust boot with the recalled program `A:52` and the library served at boot-time scan, `0xC00AAA58` was not called either (counter, [a52-end-to-end](a52-end-to-end.md) s3); it is called only because `bind_library` calls it. The firmware's own callers of `0xC00AAA58` are not decoded (`piano-sound-load.md` s2). Two candidates, untested: the program recall posts a request that a task (not run in the harness) services, or the select belongs to the front-panel/sound-menu path (`tools/arm_program_touch.py:124` also calls it by hand).

## 4. The next break (OQ50)

After a bound note-on the PNO core 1 receives no more messages than without the bind (comm 1 core 1: 29,646 bound against 29,766 unbound in 12,000 ticks; 30,906 against 30,909 in 108,000), so no key-flag or weight word reaches it, and its output stays exactly 0.0. Only the SMP chip is addressed more (1,635 against 1,548 messages), and its output does not carry the note. Candidates, none tested here: the SMP voice needs its stream (`.npno` refill placed one descriptor; the stroke data path), the piano chain tap (OQ41), or the key-flag and weight words of [pno-full-pass](pno-full-pass.md) are still not sent. A per-message trace of the first 100 ARM to PNO/SMP messages after the note (with ticks, which `--dump-msgs` does not record) is the next measurement.

## Implications

- The "library empty" blocker of the A:52 note is closed in the sense that matters for the exact path: a served library binds; the remaining silence is further down.
- Before any real-unit claim: the "ready" models and the caller-driven select are harness choices, not firmware behaviour.

## Follow-ups

1. Add tick and path to the `--dump-msgs` log, then trace the messages after the bound note-on (OQ50).
2. Decode the callers of `0xC00AAA58` (OQ49) so that a program recall binds without the harness.
3. Re-render A:52 once PNO or SMP carry the note, and score with `tools/wav_stats.py` and `audio_compare`.
