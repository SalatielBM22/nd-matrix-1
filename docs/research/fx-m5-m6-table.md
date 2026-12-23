# FX M5 / M6 table and the `kCmpResponse` words

- **Checked:** 2026-12-21
- **Sources:** [fx-vs-oracle](fx-vs-oracle.md) (D125, D133, D145, D158), [fx-defaults-flip](fx-defaults-flip.md) (D308), [fx-mod2-validation](fx-mod2-validation.md) (D90), [fx-mod-types](fx-mod-types.md), [fx-mod1-call-count](fx-mod1-call-count.md) (D186), [fx-compressor-row](fx-compressor-row.md) (D187), [fx-contexts](fx-contexts.md), [fx-leslie](fx-leslie.md), [lle-amp-stage](lle-amp-stage.md), [reverb-leftovers](reverb-leftovers.md) (D297), [pump-clock-writer](pump-clock-writer.md) (D316), [synth-knob-laws](synth-knob-laws.md) (D55), `data/fx-small-id-laws.csv`, ROADMAP 7b.1 and 7b.4. The OS v1.66 update was downloaded in this cloud session (`python tools/nord_os_urls.py 1.66`, container cut at `0x79CB30`, fnv1a64 `5fd75f195e3671be`, `ns4 inspect --verify --unpack`, `ns4_dsp_images.py`, `ns4_dsp_ldr.py --sram`) and the port and engine columns were re-run (section 1, Reproduce). The factory bank was not needed. Only derived numbers are written; no firmware bytes.
- **Question:** per effect, what is the state of M5 (ARM writes captured and replayed into the oracle with the real context words) and M6 (native engine against oracle, null depth and band error), and which gap is worth closing first?

M5 / M6 are the ROADMAP 7b.1 names. Here: **M5** = the ARM edit ids of the effect are captured and the words reach the oracle; **M6** = a port or engine render compared with the oracle, null in dB re the oracle (port column) or level / band error (engine column). Tags: VERIFIED / EMPIRICAL / ASSUMED as in `.agents/rules/provenance-in-code.md`.

## 1. Table

**Re-run 2026-12-21** on this tree (merge of `origin/main` into the PR branch, `0e63c13`) with OS v1.66 in a cloud session: the port column with `tools/fx_vs_oracle.py` (262 cases, all `match`) and the 2-frame Mod 1 rows with the same script at `--pass-frames 2`; the engine column with `fx_engine_vs_fw` (544 rows). Numbers below are the measured ones. Where the first transcription differed, the cell says so. Not re-run: the compressor row chain (`tools/fx_compressor_row.py chain` needs `target/bulk/fx_core1.script`, a boot capture that this session does not have), so the -102 .. -108 dB row figure stays transcribed from [fx-compressor-row](fx-compressor-row.md); the live-chain COMP cases of `fx_vs_oracle.py` were re-run (-553 .. -117 dB). EQ, amp and delay port nulls were not in `fx_vs_oracle.py` then (no live path); the EQ cases were added on 2026-12-22 (row below).

"Port" = the opt-in or default `FirmwareFx` port; "engine" = the pre-port native path (`--legacy-*`). Port nulls come from `tools/fx_vs_oracle.py` (fx-vs-oracle s3); engine columns from `fx_engine_vs_fw` (s4); the engine "level" is engine minus port on the noise stimulus over amounts 0 / 64 / 127.

| Effect | M5 (ARM words to oracle) | M6 port against oracle (measured) | M6 engine against port (measured, noise) | Worst null | Open |
|---|---|---|---|---|---|
| Mod 1 A-PAN, TREM (0..3) | done, laws at 44 values (D100) | -547.5 .. -100.5 dB, 4-frame stage | level -2.2 .. +5.7 dB, band spread at amt 64 up to 3.2 dB | -100.5 dB | none |
| Mod 1 RM, A-WAH, WAH (4..9) | done (D50, D100) | -544.3 .. -102.1 dB at 4 frames; at 2 frames the worst case per type is **-16.4 (WAH 0) .. -25.3 dB (RM)**, mismatching cases span -16.4 .. -48.8 dB | RM +1.1 .. +1.2 dB, band 4.8; A-WAH / WAH level -4.4 .. +4.1 dB, band spread at amt 64 7.4 .. 15.2 dB | **-16.4 dB at the default 2 frames** | calls per pass per unit (OQ38b, D186 opt-in `--mod1-unit-calls`); not an error of the routine |
| Mod 1 PUMP (10, 11) | done; Master Clock writer D316, PNO to FX transfer D353 | -547.6 .. -139.9 dB (4 frames) | level -4.0 .. +2.5 dB | -25.9 dB at 2 frames (PUMP 0), -75.6 dB (PUMP 1) | runtime tempo edit; belongs to the CHOR 5 / PUMP session |
| Mod 2 CHOR 4, 5 | done (D32, D90) | -156.3 .. -84.1 dB | up to 4.5 dB | -84.1 dB | CHOR 5 clock: other session |
| Mod 2 VIBE, FLANG, PHAS 0 / 1 | done (D37, D40, D90) | -146.4 .. -72.2 dB | up to 5.9 dB | -72.2 dB (FLANG) | hardware clips |
| Mod 2 ENS, SPIN | done (D95, D100, D114) | -156.5 .. -78.3 dB | ENS -3.1 .. +0.9 dB; SPIN 0 -0.1 .. +6.3 dB at amt 0 / 64 / 127 (**was -4.5 dB in the committed CSV; the D380 default flip is the likely cause, not isolated here; `origin/main` gives the same**) | -78.3 dB | ENS left voice registers wired ASSUMED |
| Delay time, mix, feedback | done (D64, D308 start state) | `FwDelay` not wired into the chain; time law VERIFIED | level -2.9 .. +1.1 dB | n/a | `kDlyFbkFilt`, `kDlyFbkPingPong` words (below), feedback effect types 2..11 (no port) |
| Compressor | done: `kCmpAmt` words, row (D187) | live chain COMP cases -553.3 .. -117.0 dB (re-run); row chain -102 .. -108 dB (transcribed, not re-run) | level -5.5 .. +4.2 dB (**was -10.9 .. -1.7 dB (engine lower) in the committed `fx-engine-vs-fw.csv`; the CSV predates `origin/main`, the branch gives the same numbers as `origin/main`**) | -117.0 dB (live chain) | **`kCmpResponse` (this note, D362)** |
| EQ (Amp tone stack) | done (D36, gain law 0.25 dB per count) | match, 56 of 56: 2-frame -166 .. -138 dB, 4-frame -167 .. -137 dB (2026-12-22, [fx-eq-words](fx-eq-words.md) s8) | level -0.5 .. +1.8 dB, band spread up to 5.3 dB | not measured | synth words at `2 F`; default words up to 12.5 dB off on joint mid settings (`--eq-word-laws` fixes, [fx-eq-words](fx-eq-words.md) s9) |
| Amp 1..6 drive + cabinet | done (D36 words) | direct calls: FX core 2 goldens, organ chip copies equal them word for word ([fx-amp-pno-lane](fx-amp-pno-lane.md), 2026-12-22); not in the live chain | +0.0 .. +23.9 dB at drive 5 | not measured | synth units install cabinet B (drive 127 silence fixed, [fx-amp-drive-127](fx-amp-drive-127.md)) |
| Amp LP24 / HP24 (7..9 words from `kAmpMidFreq` / `kAmpMid`; not from `0x2f730c`, [fx-eq-words](fx-eq-words.md) s5) | done (D325 default `lp24`, amp-types-789) | verified by D188 / D234: golden from the booted template, 54 Mid settings within 0.0018 dB | identical (+0.0 dB), not re-run | n/a | A:25 hardware clip |
| Reverb 0, 2..5, 7..11 | done (D91, D297) | -159.8 .. -88.0 dB (spring -137.0 .. -124.3; 30,000-call impulse and noise runs, D145) | wet +4.4 .. +16.9 dB at amt 127, tails differ | -88.0 dB | hardware tail clip; default stays engine (owner, D22) |
| Reverb 6 (Stage) | done (D297) | oracle golden, opt-in | falls back to engine | n/a | hardware tail clip |
| Rotary / Leslie | words done (D63, fx-leslie) | processor `0x1256AD` word for word, FIR0 (D304, D358); not re-run | B3 clip score 3.42 against 7.90 (transcribed) | n/a | presence -5.7 dB, default held (D22) |

Result of the re-run against the first transcription: every **port null range is identical** (262 of 262 cases `match`; the 4-frame port numbers equal the committed `fx-vs-oracle.csv` and the 2-frame ones equal `fx-vs-oracle-mod1-2frame.csv`). The **engine columns differ in four places** because the committed `fx-engine-vs-fw.csv` is older than the tree (the branch and `origin/main` produce byte-identical `fx_engine_vs_fw` output, so the PR changes none of it): the compressor (amt 127: -10.9 to +4.2 dB; cause not isolated), the Mod 2 SPIN (amt 127: -4.5 to +6.3 dB) and WAH 1 (band spread 16.9 to 10.5 dB) rows (D380 flip is the likely cause, not isolated), and the RM band spread (4.3 to 4.8 dB). The "RM / A-WAH / WAH -16 .. -26 dB" 2-frame claim was too narrow: the worst per type is -16.4 .. -25.3 dB and the mismatching cases reach -48.8 dB. The PUMP 2-frame worst is -25.9 dB, not -16 dB. The committed CSVs were not regenerated here.

Reading: no port is worse than -60 dB against the oracle **except** the RM / A-WAH / WAH / PUMP rows at the default 2-frame call, and that is a call-length question (the oracle pass is 4 frames; the ARM sets 1 block for organ and piano units and 2 for synth units), already answered in D186 with the opt-in `--mod1-unit-calls`. Its default flip waits on the per-unit call count (OQ38b), which needs the ARM Mod 1 stage install (not in the boot stream); that needs the vendor files and the ARM harness and is **not done here** (see Follow-ups). No priority-1 cause hunt is therefore open that this session could close without them.

## 2. `kCmpResponse`: it does write words (priority 2)

The notes [fx-compressor-row](fx-compressor-row.md) s2, [fx-eq-words](fx-eq-words.md) s6 and `tests_fw_eq_chain.rs` said `kCmpResponse` writes no value dependent word. [synth-knob-laws](synth-knob-laws.md) s2 (D55) corrected that: the id is a 2 step id whose cell is Q16.16. The committed table `data/fx-small-id-laws.csv` (rows `0x1ab`, `q16`) holds the words:

| `kCmpResponse` | `DM(0xB0148)` = `c[-0x20]` (attack, left) | `DM(0xB014A)` = `c[-0x1E]` (release, left) |
|---|---|---|
| 0 | `0x3DD10AC8` = 0.102071 | `0x39F18800` = 4.607e-4 |
| 1 | `0x3CBA9680` = 0.022777 | `0x3B16D300` = 2.3014e-3 |

The right words `c[-0x1F] = 1.0` and `c[-0x1D] = 0.04` (`0xB0149`, `0xB014B`) do not change. Offsets match `fw_compressor::ctx::ATTACK` and `RELEASE` of row 0 (`I1 = 0xB0168`). The engine had used one constant pair for every value (`fw_map::CMP_ATTACK`, "same for every `kCmpResponse` value captured": a capture with the plain integer cell).

- VERIFIED (words): the committed CSV `docs/research/data/fx-small-id-laws.csv`, produced by `tools/arm_edit_knobs.py capture --small` (needs the booted ARM harness, not re-run here; [synth-knob-laws](synth-knob-laws.md) s2). Test `fx::fw_params::tests::the_response_constants_equal_the_committed_csv_rows` parses that CSV and compares all four words (a one copy check against the capture file, not against the firmware).
- EMPIRICAL (role): attack / release pair position in the routine model ([fx-routine-models](fx-routine-models.md)).
- ASSUMED: value 1 is the panel's "fast" position (`comp_fast`); the polarity needs one UI capture of the label or a clip.
- Port: opt-in `FirmwareFx::compressor_response` (`--fx-compressor-response`), default off, nothing flipped. At value 0 the words equal the old constants to 6 digits.
- Tests (cargo `-p nord-core --lib fx::`): `opt_in_response_changes_the_firmware_compressor_with_the_flag` (fails before the change: both renders were identical), `opt_in_response_follows_a_live_flag_change_and_a_rebuilt_stage`, `firmware_compressor_ignores_the_response_flag_by_default`, `compressor_response_is_opt_in_and_parses`.

Not done: M6 null of the response words against the oracle chain (needs the FX image and `fx_live_install`, vendor files), and the delay words `kDlyFbkFilt` 0..3 and `kDlyFbkPingPong` (`DM(0xC1CEF..CFF, 0xC1D00)`): the CSV rows exist but no delay feedback port exists to receive them (fx-vs-oracle s5: "port first"), so wiring them is the next PR together with the feedback filter routine.

## Implications

- The effect ports are oracle-exact; what separates the native render from the firmware is call length (Mod 1), the unported delay feedback path, the amp drive tables, and reverb level, none of it fixable from the repo alone.
- `kCmpResponse` is a real firmware input; the stale "no DSP effect" claim is marked superseded in [fx-compressor-row](fx-compressor-row.md), [fx-eq-words](fx-eq-words.md), [fx-contexts](fx-contexts.md), [fx-reverb-leslie](fx-reverb-leslie.md) and [fx-type-map](fx-type-map.md).

## Follow-ups

1. With the vendor files: `fx_live_install` + `tools/fx_compressor_row.py chain` with `kCmpResponse` 1 words, record the null (expected -100 dB class like the row).
2. Delay feedback filter / ping-pong words: port the feedback routine, then wire `kDlyFbkFilt` / `kDlyFbkPingPong` from `fx-small-id-laws.csv` and compare in the oracle.
3. Per-unit Mod 1 call count (OQ38b): ARM run that installs the Mod 1 stage, then `tools/fx_mod1_pass_calls.py dispatch`.
4. Cabinet B of the synth units is done (2026-12-23, [fx-synth-cabinet](fx-synth-cabinet.md)). Open: LP24 / HP24 A:25 clip; hardware clip for `comp_fast` polarity. The EQ 4-frame compare and the organ chip drive and cabinet are done (2026-12-22).

## Reproduce

Table columns (need the user's own OS image under `.reference/`, [AGENTS.md](../../AGENTS.md) "Local reference data"). Re-run 2026-12-21 in a cloud session on tree `0e63c13`, outputs in the session scratchpad (not committed):

```bash
python tools/nord_os_urls.py 1.66   # download the zip, unzip, cut the container at 0x79CB30, length 4037080
cargo build --release -p nord-core -p nord-sharc -p nord-tools
./target/release/ns4 inspect .reference/fw_v1.66.bin --verify --unpack target/fw_unpacked
uv run python -I tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/DSP
uv run python -I tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin --sram target/FX
# M6 port against oracle (columns 3 and 5): 262 cases, all match, about 6 min on 4 cores
uv run python -I tools/fx_vs_oracle.py --image target/FX/core1_sram.bin --out fx-vs-oracle.csv
# Mod 1 at 2 frames: the same script with "--pass-frames", "4" changed to "2" and --only M1-RM0 ... M1-PUMP1
# M6 engine against port (column 4): 544 rows, about 2 min
./target/release/fx_engine_vs_fw > fx-engine-vs-fw.csv
# compressor row chain (NOT re-run: needs target/bulk/fx_core1.script from the boot capture)
uv run python -I tools/fx_compressor_row.py chain target/FX/core1_sram.bin target/bulk/fx_core1.script
```

This note's own claims:

```bash
cargo test -p nord-core --lib fx::
python3 -c "import csv;[print(r['values'],r['dm_word'],r['words']) for r in csv.DictReader(open('docs/research/data/fx-small-id-laws.csv')) if 'kCmpResponse' in r['name'] and r['mode']=='q16' and r['dm_word'] in ('0xb0148','0xb014a')]"
```
