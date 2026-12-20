# ARM probe scripts on OS v1.68: address table, translation and what was run

- **Checked:** 2026-12-20 (`main` @ `03826a60`).
- **Sources:** local files `.reference/os1.66/` and `.reference/os1.68/` (the two `.exe` of [os-update-input](os-update-input.md), container cut with the `find_container` rule of `os_update/mod.rs`: offsets `0x79CB30` and `0x79C330`, fnv1a64 `5fd75f195e3671be` and `61eb4b85d225b702`), unpacked with `ns4 inspect --verify --unpack` (all six segments checksum OK on both); `tools/fw_addr_map.py`; [os-version-agnostic-loading](os-version-agnostic-loading.md) s4 and s5; [arm-layout-discovery](arm-layout-discovery.md).
- **Question:** the 67 probe scripts `tools/arm_*.py` that carry their own `0xC0xxxxxx` literals were v1.66 only. Which can run on v1.68, how, and which cannot?

Only addresses, counts and equality of outputs are recorded; no firmware bytes (D20, D128).

## 1. Mechanism

| Piece | What it does |
|---|---|
| `tools/arm_addr_table.py` | Reads every `0xC0xxxxxx` literal of `tools/arm_*.py` (427 distinct) and writes `docs/research/data/arm-addr-v166-v168.csv` (`v166, v168, kind, support`). `kind`: `code` 340 and `data` 37 (`fw_addr_map.map_address`: masked instruction windows, literal-pool votes), `unmapped` 50. `delta` (neighbour delta, words checked) and `bytes` (unique byte window) are tried before `unmapped`; they matched none of the 50. |
| `arm_layout.translate_modules` | Rewrites the module level constants of every loaded `arm_*` module (ints, tuples, lists, sets, dict keys and values) and the default arguments of their functions and methods (a default is fixed when the function is defined, so rebinding the module name does not reach it: `arm_model_paths.parse_names` read the string table at the v1.66 address and crashed). Runs once per module (`_ARM_LEGACY_TRANSLATED`). |
| `arm_layout.bind` | On a v1.68 image (its `flow_control` equals the table row of the v1.66 one, `0xC006CA94`) it translates the probe modules first, then rebinds the 27 harness constants (which win). It prints the count and every `module.NAME` that still holds an address without a v1.68 equivalent. On any other image it says the script is v1.66 only. `ArmEmu` calls `bind`, so every emulator script gets it; eight static scripts that read the image themselves (`arm_piano_path`, `arm_leslie_settings`, `arm_vox_slots`, `arm_key_timing`, `arm_xref`, `arm_keybed_link`, `arm_sender_sites`, `arm_vox_tone`) now call `al.bind(code)` after reading it. |

Limits (VERIFIED by reading the code): only module level names and defaults are reached. An address written inline in a function body, or computed from another one at run time, stays at its v1.66 value (AST count over the 67 files: 229 module level constants, 19 inline). The table is v1.66 to v1.68 only: a third OS needs a third table (`arm_addr_table.py OLD NEW --out`).

## 2. What was run (v1.66 image and v1.68 image, same command)

Equality means the same output text, or the same output after replacing hex addresses where the output prints addresses of the image. Commands: `uv run python tools/<script> <args> target/fw_unpacked[_v168]/bank0_CODE.bin ...` (Unicorn 2.1.4).

| Script (args) | v1.66 | v1.68 | Result |
|---|---|---|---|
| `arm_keydown` (`--note 60 --velocity 100`) | ok | ok | identical output. On `origin/main` the same command on v1.68 stops with `boot stopped at 0xc0075d94` (before: crash, after: identical to v1.66) |
| `arm_boot registry` (`--csv`) | ok | ok | 423-line edit registry CSV **byte identical** |
| `arm_organ_weights keymap` (`--csv`) | ok | ok | CSV **byte identical** |
| `arm_pass_script model --model 1` | ok | ok | script file **byte identical** |
| `arm_model_paths` | ok | ok | output identical (needs the default argument translation) |
| `arm_bank`, `arm_sweep`, `arm_steady`, `arm_boot_full` | ok | ok | same counts (`nulls`, instruction counts); only the stop `pc` values differ (image addresses) |
| `arm_zones` | ok | ok | identical after replacing heap pointers (`0x9xxxxxxx`) |
| static: `arm_sender_sites`, `arm_vox_tone`, `arm_leslie_settings`, `arm_key_timing table` | ok | ok | identical |
| static: `arm_piano_path fields`, `arm_xref mmio`, `arm_vox_slots`, `arm_keybed_link` (the last two with `--with capstone`) | ok | ok | same rows, addresses shifted with the image |
| `arm_boot layer` | ok | ok | **109 against 110 subscribed edit ids**: v1.68 adds `0x364 0x365 0x366 0x368 0x36c` and lacks `0x363 0x369 0x36a 0x36b`. The registry is identical (row above). Not explained: an OS difference in the organ layer subscription or a harness effect (`LAYER_BASE` is a harness scratch address, not translated). Open |

Not run: `arm_capture`, `arm_edit_capture` (timed out at 250 s on both images with the same output), `arm_piano_load`, `arm_sample_probe`, `arm_sy_voice` (need an `.ns4b` member name), `arm_zone_capture` and the other scripts of the 67 (not counted): translated by the same mechanism, not executed. Do not read the scripts above as a proof for the rest.

## 3. What does not work on v1.68

| Script | Why |
|---|---|
| `arm_sy_kernel_rule`, `arm_sy_pitch_law` (v1.68: `UC_ERR_MAP`, `ZeroDivisionError`), `arm_sy_slot_probe`, `arm_sy_voice` | They hook instructions inside the SY1SY2 voice update function (`0xC01E00AC`, hooks `0xC01E0694` to `0xC01E2D08`) and read its kernel cells (`0xC0544D48` to `0xC0545128`). That function was recompiled: no masked window of 2 to 16 words matches at any offset, so there is no equivalent address to translate. A port needs the new disassembly. |
| 50 `unmapped` addresses in total | 33 in `0xC01D6970 .. 0xC01E2D08` (that function and its neighbours), 7 kernel cells `0xC0544D48 .. 0xC0545128`, and 10 others (`0xC0001BAC`, `0xC010E36C`, `0xC0236410`, `0xC0544000`, `0xC054B000`, `0xC05B0454`, `0xC0600000`, `0xC0F10000`, `0xC0F20000`, `0xC0F21000`; bss, heap or harness addresses). `bind` lists every constant that holds one. |

## Implications

1. The harness scripts that reproduce the boot, the edit registry, the organ key map and the pass script give the same results on v1.66 and v1.68; the boot capture is not v1.66 only any more.
2. One observable difference remains (organ layer subscriptions, 109 against 110 ids).
3. The four `arm_sy_*` scripts stay v1.66 only until their hooks are re-found in the recompiled voice update function.

## Follow-ups

- Explain the 9 ids of `arm_boot layer` (compare the v1.68 organ layer constructor).
- Run the remaining scripts of s2 "not run" with their local inputs and add them to the table.
- Port the four `arm_sy_*` scripts by hand.
