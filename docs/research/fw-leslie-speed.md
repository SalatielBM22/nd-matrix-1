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

## Follow-ups

- Typed register generator for the Leslie (above), then re-measure against the 0.8 ms block budget.
- The earlier 8 minute render of `--leslie-ring firmware --leslie-drive program` came from a binary built with a deliberately broken window lookup (a scratch ablation), not from the Leslie; it is not reproducible on `origin/main`.
