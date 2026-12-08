# Firmware Leslie: cheaper executor, same bits (page table of the memory windows)

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `crates/nord-core/src/fx/fw_leslie*.rs` (this branch), a scratch benchmark (not committed) calling `FwLeslie::process_block` 20,000 times on a sine input, `ns4 render-patch "B3 Chords n Solo" --notes 48,60,64,67,72 --frames 480000 --hold 450000 --firmware-all --firmware-routing [--leslie firmware ...]` (release, process CPU time) of `origin/main` against this branch. Numbers only.
- **Question:** the firmware Leslie costs 1.2 s of CPU per second of audio ([leslie-default-flip-evidence](leslie-default-flip-evidence.md) s3); can its executor be made cheaper while every output bit stays the same?

## What was done

The generated port (`fw_leslie_main_*.rs`, 1,886 straight-line steps per call, only two loops of 62 iterations) looked up every address by scanning up to 15 memory windows. `fw_leslie_pages.rs` maps each 64 word page to the (at most 3) windows that overlap it, in window order, so the first hit equals the scan; a page with more overlaps makes the map fall back to the full list. `Leslie::set_speed_words` and `set_drive` store a word only when it changed (the organ layer calls both every frame; the routine never writes these words). No allocation on the audio path; the generated files are untouched (`tools/fx_leslie_rust_gen.py` still reproduces them).

## Results

| Measure | Before (`origin/main`) | After | Status |
|---|---|---|---|
| Executor, one call (2 frames), single precision, ring `advance` | 13.4 us | **9.0 us** (-33 %) | EMPIRICAL (release, 20,000 calls, loaded host) |
| Same, 40 bit path (`FwLeslieE40`) | 18.8 us | 14.8 us | EMPIRICAL |
| `render-patch`, 10 s, engine rotary | 4.1 s CPU | 4.1 s CPU | EMPIRICAL |
| `render-patch`, 10 s, `--leslie firmware` | 16.5 s CPU | **13.2 s CPU** | EMPIRICAL |
| Leslie share (both organ layers), CPU per second of audio | 1.24 s | **0.90 s** (-27 %) | EMPIRICAL |
| Per 128 frame block (2.67 ms of audio) | 3.3 ms | 2.4 ms | derived |
| Output hashes | identical WAV hashes for default ring, `--leslie-ring firmware` and `--leslie-drive program`; 20,000 call hashes of the executor equal for the three rings and the 40 bit path | | VERIFIED (run, tests `tests_fw_leslie_speed`) |

Equal bits: `the_single_precision_path_keeps_its_output_bits_for_every_ring`, `the_40_bit_path_keeps_its_output_bits` (hashes taken before the change), `redundant_word_writes_change_nothing`, `the_page_table_gives_the_same_slot_as_the_window_scan` (every address around the Leslie windows and around adjacent, overlapping and over-full window sets), and the existing oracle goldens (`tests_fw_leslie_golden`: bit exact against the oracle, all pass).

## What did not help

| Try | Result |
|---|---|
| `#[inline(always)]` on every access and operation helper | slower: 12.9 to 14.6 us, 40 bit path 50 us (code growth) |
| `#[inline(never)]` on them | slower warm (13.2 us), no gain in the full render (13.3 s CPU) |
| `codegen-units = 1` | no change (9.1 to 10.4 us) |
| Removing the window lookup altogether (ablation, wrong output) | 7.2 us: the lookup is now at most 20 % of the call |

## Blocker that remains

The budget is **not met**: 0.90 s of CPU per second of audio is 2.4 ms per 128 frame block, three times the 0.8 ms of the whole engine (TD-14). The cost is spread over about 1,400 straight-line steps of about 5 ns (typed `V` register pairs, 835 float operations in two lanes, 475 pair loads, 203 stores); there is no hot loop to cut. The next step is an executor that does not interpret tagged registers: a planner that types every register (word or float) at generation time, resolves the constant addresses (`I1`-relative rows and the fixed windows) to memory offsets, and keeps the registers in plain `f32` / `u32` arrays, the way the B3 Bass stage was made fast (D192, D198, D208). That is a change of `tools/fx_leslie_rust_gen.py` and of the 140 KB of generated code, checked by the same oracle goldens and the fingerprints added here. Not done in this change.

## Second attempt: f64 registers (D300, 2026-12-07): no gain, not pursued

- **Checked:** 2026-12-07. **Sources (local):** a scratch `Fp` implementation on plain `f64` (registers `f64`, a store rounds to the 32 bit significand and keeps the stored `f32`, the technique of the Bass fast mode, D299) run through the same generated port, `FwLeslie::process_block` with the deterministic input of `tests_fw_leslie_speed`, 3,000 calls, best of 7, four runs on a loaded host (release). Not committed.
- **Question:** can the Bass fast mode (hardware f64, rounding only at stores) make the Leslie cheap enough to be a default, with the exact path as an opt-out?

| Path | us per call (four runs) | RMS error against the 40 bit path |
|---|---|---|
| 40 bit (`FwLeslieE40`, exact) | 17.3 to 29.5 | 0 |
| single precision (`FwLeslie`, what `--leslie firmware` runs) | 15.4 to 17.1 | -87.9 dB |
| plain f64 registers | 24.6 to 27.1 | -113.5 dB |

- **Result:** the f64 registers are not faster. The single precision path already is hardware float, and the 40 bit path already adds in `f64` (`fw_ext40.rs`, the integer path is only taken on a tie or a far add). A call is about 1,900 straight line steps of 5 to 8 ns each (tagged `V` registers, the window and page lookup of every access, flags per instruction); single precision and the 40 bit path are within 1.5x of each other although their arithmetic differs a lot, which suggests the arithmetic is a small part of a call (not profiled step by step). The f64 variant measured 7.5 us per call above the top of the single precision range (24.6 to 27.1 against 15.4 to 17.1 us, about 1.5x slower); the rounding of every float that becomes a word is a likely cause, also not profiled. Projected gain of the Bass technique here: below 1.0x. The gate (at least 1.5x) fails and nothing was implemented.
- **Side result:** f64 registers are 25.6 dB closer to the exact path than the single precision default (-113.5 against -87.9 dB RMS) at 1.5x the cost; not worth a mode.
- **What would pay:** the Bass route, hand written equations with untyped registers and direct memory (no tags, no lookups, constant addresses), est. 3 to 5x. It is safest written by hand: a typed generator would emit a second, larger set of firmware derived code, and D128 only lets that baseline shrink (`tools/fw-derived-baseline.txt`; the existing `fw_leslie_main_*.rs` are not listed there, so check `tools/check_fw_derived.py` before adding generated code). About 1,900 steps; one section at a time against the generated port as oracle, the same method as D299.

## Probe: one hand written step against the generated one (2026-12-07)

- **Checked:** 2026-12-07. **Sources (local, scratch test, not committed):** the 7-step interpolation block that `fw_leslie_main_a.rs` repeats (`MODIFY I6 += 0x41`, two pair loads, two multiplies, the PE swap, the add, a pair store; 8 blocks per run), copied verbatim from the generated port and run on `Core<f32>`, against the same equations on flat `u32` arrays with constant offsets and the single precision flush of `fw_ext40.rs`. 200,000 runs, best of 5, release, loaded host.
- **Question:** is the hand written route faster than the generated executor, as the Bass was (D299)?

| Version | ns per step | ns per 7-step block |
|---|---|---|
| generated (`Core<f32>`) | 6.39 | 44.7 |
| hand written, flat memory | 0.50 | 3.5 |

- **Equal bits:** all 64 words of the written window are identical after the run (asserted in the probe). EMPIRICAL for the one block shape; the whole routine is not ported.
- **Result:** about **13x** on this block. It is the simplest shape in the routine (no flags, no conditional moves, no circular pointers, one lookup free address pattern), so the whole routine will gain less; the 3 to 5x estimate is not contradicted and is probably conservative for the straight arithmetic parts. Not measured: the conditional steps, the circular buffers of the cabinet rows, the 40 bit path.
- **Implication:** the estimate that was based on the Bass now has a Leslie specific data point; the full port is worth doing section by section if the 0.8 ms budget matters. Not started.
## Implications

- The Bass fast mode (D299) does not transfer to the firmware Leslie: its cost is the executor, not the number format. The firmware Leslie stays at about 0.90 s of CPU per second of audio (2.4 ms per 128 frame block) and the 0.8 ms budget stays unmet.
- Single precision stays the `--leslie firmware` path; f64 registers are 25.6 dB closer to the exact path but 1.5x slower, so no mode is added.

## Follow-ups

- Hand written Leslie equations with untyped registers and constant addresses, one section at a time against the generated port (the D299 method), then re-measure against the 0.8 ms block budget. Not started.
- A typed register generator (the earlier idea) only if `tools/check_fw_derived.py` accepts the generated output (D128).
- The earlier 8 minute render of `--leslie-ring firmware --leslie-drive program` came from a binary built with a deliberately broken window lookup (a scratch ablation), not from the Leslie; it is not reproducible on `origin/main`.
