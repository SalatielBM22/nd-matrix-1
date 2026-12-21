# FX M5 / M6 table and the `kCmpResponse` words

- **Checked:** 2026-12-21
- **Sources:** [fx-vs-oracle](fx-vs-oracle.md) (D125, D133, D145, D158), [fx-defaults-flip](fx-defaults-flip.md) (D308), [fx-mod2-validation](fx-mod2-validation.md) (D90), [fx-mod-types](fx-mod-types.md), [fx-mod1-call-count](fx-mod1-call-count.md) (D186), [fx-compressor-row](fx-compressor-row.md) (D187), [fx-contexts](fx-contexts.md), [fx-leslie](fx-leslie.md), [lle-amp-stage](lle-amp-stage.md), [reverb-leftovers](reverb-leftovers.md) (D297), [pump-clock-writer](pump-clock-writer.md) (D316), [synth-knob-laws](synth-knob-laws.md) (D55), `data/fx-small-id-laws.csv`, ROADMAP 7b.1 and 7b.4. No vendor file was downloaded for this note; the table is read from the repo notes (no firmware number is new here).
- **Question:** per effect, what is the state of M5 (ARM writes captured and replayed into the oracle with the real context words) and M6 (native engine against oracle, null depth and band error), and which gap is worth closing first?

M5 / M6 are the ROADMAP 7b.1 names. Here: **M5** = the ARM edit ids of the effect are captured and the words reach the oracle; **M6** = a port or engine render compared with the oracle, null in dB re the oracle (port column) or level / band error (engine column). Tags: VERIFIED / EMPIRICAL / ASSUMED as in `.agents/rules/provenance-in-code.md`.

## 1. Table

**Transcribed, not re-run.** Every figure below is copied from the cited note; no command was executed for this table in this session (the vendor files were not downloaded). The commands that produce each column are in Reproduce.

"Port" = the opt-in or default `FirmwareFx` port; "engine" = the pre-port native path (`--legacy-*`). Port nulls come from `tools/fx_vs_oracle.py` (fx-vs-oracle s3); engine columns from `fx_engine_vs_fw` (s4).

| Effect | M5 (ARM words to oracle) | M6 port against oracle | M6 engine against port | Worst null | Open |
|---|---|---|---|---|---|
| Mod 1 A-PAN, TREM (0..3) | done, laws at 44 values (D100) | -542 .. -100 dB, 4-frame stage | level up to 5.7 dB, band 2 to 3 dB | none (> -100) | none |
| Mod 1 RM, A-WAH, WAH (4..9) | done (D50, D100) | -544 .. -102 dB at 4 frames; **-16 .. -26 dB at 2 frames** | A-WAH / WAH band spread 13 to 17 dB | **-16 dB at the default 2 frames** | calls per pass per unit (OQ38b, D186 opt-in `--mod1-unit-calls`); not an error of the routine |
| Mod 1 PUMP (10, 11) | done; Master Clock writer D316, PNO to FX transfer D353 | -548 .. -140 dB (4 frames) | up to 4 dB | -16 dB at 2 frames (same cause) | runtime tempo edit; belongs to the CHOR 5 / PUMP session |
| Mod 2 CHOR 4, 5 | done (D32, D90) | -156 .. -84 dB | up to 4.5 dB | -84 dB | CHOR 5 clock: other session |
| Mod 2 VIBE, FLANG, PHAS 0 / 1 | done (D37, D40, D90) | -146 .. -72 dB | up to 5.9 dB | -72 dB (FLANG) | hardware clips |
| Mod 2 ENS, SPIN | done (D95, D100, D114) | -156 .. -78 dB | up to 4.5 dB | -78 dB | ENS left voice registers wired ASSUMED |
| Delay time, mix, feedback | done (D64, D308 start state) | `FwDelay` not wired into the chain; time law VERIFIED | level -2.9 .. +1.1 dB, echo 411 ms equal | n/a | `kDlyFbkFilt`, `kDlyFbkPingPong` words (below), feedback effect types 2..11 (no port) |
| Compressor | done: `kCmpAmt` words, row (D187) | -102 .. -108 dB with the row words | engine 1.7 .. 10.9 dB lower | -102 dB | **`kCmpResponse` (this note, D362)** |
| EQ (Amp tone stack) | done (D36, gain law 0.25 dB per count) | not run live (2-frame port, 4-frame pass) | up to 5 dB at shelf corners | not measured | 4-frame live compare, mid law capture |
| Amp 1..6 drive + cabinet | done (D36 words) | install failed in the oracle (tables in the PNO image); cabinet fingerprint exact | +4 .. +24 dB at drive 5 | not measured | drive 127 silent in the port (OQ38a), PNO-lane install |
| Amp LP24 / HP24 (7..9 words, consumer of `0x2f730c`) | done (D325 default `lp24`, amp-types-789) | not run live (no drive path) | identical (+0.0 dB) | n/a | A:25 hardware clip |
| Reverb 0, 2..5, 7..11 | done (D91, D297) | -160 .. -88 dB (fx-vs-oracle s3.3; 30,000-call impulse and noise runs, D145) | wet +4 .. +17 dB, tails differ | -88 dB | hardware tail clip; default stays engine (owner, D22) |
| Reverb 6 (Stage) | done (D297) | oracle golden, opt-in | falls back to engine | n/a | hardware tail clip |
| Rotary / Leslie | words done (D63, fx-leslie) | processor `0x1256AD` word for word, FIR0 (D304, D358) | B3 clip score 3.42 against 7.90 | n/a | presence -5.7 dB, default held (D22) |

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
4. Amp drive 127 and the EQ 4-frame compare on the PNO lane; LP24 / HP24 A:25 clip; hardware clip for `comp_fast` polarity.

## Reproduce

Table columns (all need the user's own OS image under `.reference/`, [AGENTS.md](../../AGENTS.md) "Local reference data"; not run for this note, so no output is recorded):

```bash
# M6 port against oracle (columns 3 and 5)
cargo build --release -p nord-sharc -p nord-tools
uv run python -I tools/fx_vs_oracle.py --image FX/core1_sram.bin --out docs/research/data/fx-vs-oracle.csv
# M6 engine against port (column 4)
cargo run --release -p nord-tools --bin fx_engine_vs_fw > docs/research/data/fx-engine-vs-fw.csv
# compressor row chain
uv run python -I tools/fx_compressor_row.py chain
```

This note's own claims:

```bash
cargo test -p nord-core --lib fx::
python3 -c "import csv;[print(r['values'],r['dm_word'],r['words']) for r in csv.DictReader(open('docs/research/data/fx-small-id-laws.csv')) if 'kCmpResponse' in r['name'] and r['mode']=='q16' and r['dm_word'] in ('0xb0148','0xb014a')]"
```
