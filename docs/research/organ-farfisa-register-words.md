# Farfisa register words and organ-only Pipe against the LLE lane: 15 tab, drawbar and filter words carry most of the register; the `0xC2C2C` block alone does not but contributes in combination; native Pipe sits 5.0 dB under the lane

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 container and factory bank as in [organ-level-lle-grid](organ-level-lle-grid.md), `lle_golden --scenario pno-key` with `NS4_LLE_DM_POKE`, `NS4_LLE_DM_TRACE`, `NS4_LLE_DM_RWATCH`, `sharc-disasm`, `ns4 store-program --organ-only` (new), `tools/organ_farfisa_poke.py` (new), `tools/organ_level_census.py`. Raw rows: `data/organ-farfisa-word-pokes.json` (210 lane runs), `data/organ-level-pipe-organ-only.json` (12 rows). Tags follow `.agents/rules/provenance-in-code.md`.
- **Question:** (1) what do the words `DM 0xC2C2C..0xC2C3C` do in PNO core 1, and how much of the Farfisa native-minus-lane spread (+0.3 to +33 dB, 30 sounding program and note settings of [organ-level-lle-grid](organ-level-lle-grid.md)) do they, and the three ranges `0xC2CC8..0xC2CD3`, `0xC2D5A..0xC2D5E`, `0xC2D76..0xC2D79`, explain when only they are changed; (2) what is the organ-only native-minus-lane gap of the Pipe programs that sound, against the `+14.4 dB` arithmetic.

Convention of D374 and [organ-level-lle-grid](organ-level-lle-grid.md): mono, RMS 0.0875 to 0.2375 s after the first sound, 12,000 ticks, host in DAC terms, delta = native `chain` (organ FX off) minus host minus `SWELL_BOOT_DB` (4.1537 dB).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The `0xC2C2C..0xC2C3C` block is a filter state block with four ARM inputs; it alone does not carry the register level, but it contributes in combination with the three ranges (finding 2).** Of its 17 addresses the ARM posts four, once, at tick 322 (before the key at tick 1500): `C2C2C` (flag 0 or 1.0), `C2C36` and `C2C38` (0.9969 / 0.9938 for the all-stops registration, 0.9971 to 0.9972 / 0.9941 to 0.9943 for one drawbar), `C2C3C` (0.389 all stops, 0.297 or 0.248 for one drawbar). Nine others (`C2C2E..C2C34`, `C2C3A`, `C2C3B`) are written by the SHARC every tick from tick 1501 (the key); four (`C2C2D`, `C2C35`, `C2C37`, `C2C39`) stay 0. Per-sample code of PNO core 1 reads the coefficients at pc `0x122CEC` (`C2C36`), `0x122CF0` (`C2C3A`), `0x122CF4` (`C2C38`), `0x122CF9` (`C2C3C`), `0x122CFC` (`C2C2E`), `0x122D10` (`C2C2C`), `0x122E87..0x122EAA` (`C2C2F..C2C34`), 42,236 reads each (21,118 for `C2C3C`) in 12,000 ticks. Poking the all-stops values of these four words into the 10 programs moves the lane by **-0.97 dB on average (-6.6 to +0.1)**, share of the full effect **-0.11** (the block alone does not carry the level; the main session's hypothesis is not confirmed). | EMPIRICAL (trace and poke runs) |
| 2 | **The three other ranges carry the lane's register dependence.** Poking the 15 ARM-posted words of `0xC2CC8..0xC2CD3` (8: two scalar words, 0.117 and 0.061 at all stops, and six tab weights, 0.75 per enabled tab), `0xC2D5A..0xC2D5E` (5) and `0xC2D76..0xC2D79` (4, decreasing coefficients 0.602, 0.181, 0.126, 0.090) of the all-stops Farfisa II into every program brings each drawbar variant to within **2.14 dB of its family's all-stops lane (mean 1.36 over the 18 cells that differ from all stops; 1.02 over all 24 variant cells, which include 6 all-stops controls at 0.00)**; adding the four block words brings it to **0.00 dB on 24 of 24 variant cells** (3 notes, 8 variants), where the unpoked variants sit up to 28.1 dB (mean 10.7 over 24, 14.3 over the 18) away. So the three ranges carry most of the lane's register dependence and the block closes the last 2 dB in combination; in this grid (drawbar variants of two programs, velocity 100) the register enters the level only through these 21 words. | EMPIRICAL |
| 3 | **Share of the lane's register move per set** (cells where the full move is at least 3 dB, n = 18; share = poked lane move over full move): tab range alone **0.46** (up to 0.98), `0xC2D5A` range -0.07, `0xC2D76` range 0.10, the block -0.11, the three ranges together **0.87** (0.62 to 1.00), all 21 words 1.00 (by definition: the share is relative to the all-words move). The parts do not add (0.46 - 0.07 + 0.10 = 0.49 against 0.87): the stages multiply. | EMPIRICAL |
| 4 | **The native-minus-lane spread is not removed; its cause is the native register law.** Delta range and sd (dB, 30 cells): unpoked +0.3 to +33.0, sd 7.47; block +0.4 to +32.9, sd 8.21; tab range -3.6 to +17.7, sd 5.47; `0xC2D5A` range +1.7 to +27.7, sd 5.98; `0xC2D76` range -0.6 to +31.1, sd 7.02; three ranges -5.6 to +17.7, sd 6.45; all 21 words -5.7 to +17.7, sd 6.77. With the lane's register dependence removed, what is left is the native's own: for a single drawbar the native is a constant 13.4 to 14.9 dB (Farfisa II) or 10.2 to 10.5 dB (Tiny Transistor) under the all-stops program whichever drawbar it is, while the lane is 4.1 to 18.9 dB (Farfisa II) and 8.4 to 28.1 dB (Tiny Transistor) under it and depends on which one (table below). Words applied alone do not "explain" the spread: they explain the lane, and show that the native sums drawbars where the firmware gates paths by tab. | EMPIRICAL |
| 5 | **Pipe organ-only: native `chain` is 5.0 dB under the lane (swell-corrected), 0.9 dB without the swell term, on 3 of 4 programs; 3.4 to 3.9 dB on the fourth.** `ns4 store-program --organ-only` (new, opt-in) keeps the Organ section and silences Piano and Synth in both scenes. Rehearsal Pipes (Pipe1): -5.03, -5.02, -5.01 at notes 48, 60, 72; 90s Organ (Pipe1, layer level 0.535): -5.04, -5.04, -5.00; Space Drama II (Pipe2): -5.01, -5.24, -5.22; Cathedral Pipes (Pipe2): -3.45, -3.77, -3.90. The LLE lane is unchanged by the edit (note 60: -30.80 / -40.07 / -34.22 / -27.32 dB against -30.79 / -40.07 / -34.22 / -27.32 before). The earlier +16.7, +20.3, +18.4, +6.7 dB were the native Synth layer, not the organ. | EMPIRICAL |
| 6 | **The `+14.39 dB` (`LEGACY_BUS_OVER_UNIT`) is not a gap to correct.** Native organ-only is already within 5.0 dB (0.9 dB uncorrected) of the lane with that constant in place; adding or removing 14.4 dB would make it 19.4 or 9.4 dB wrong. The `-5.0` carries `SWELL_BOOT_DB`, measured on Vox J3 only; whether the Pipe lane carries the same 4.15 dB swell attenuation is untested, so the Pipe gap is **-5.0 dB if it does, -0.9 dB if it does not**. | EMPIRICAL |

Single-drawbar response against the all-stops program of the same family at note 60, velocity 100 (dB; lane from the unpoked run, native = lane + delta difference; rows of `data/organ-farfisa-word-pokes.json`):

| Drawbar | Farfisa II lane | Farfisa II native | Tiny Transistor lane | Tiny Transistor native |
|---|---|---|---|---|
| `800000000` | -4.1 | -13.4 | -28.1 | -10.5 |
| `000800000` | -18.9 | -14.0 | -15.6 | -10.2 |
| `000000008` | -13.7 | -14.9 | -8.4 | -10.2 |

## 2. Reproduce (paths relative to the repository root; `.reference/` and `target/` are git-ignored)

Setup as in [organ-level-lle-grid](organ-level-lle-grid.md) s2 (six copies of the lane directory, `$D1..$D6`, each with `boot_log.jsonl` in its root and `arm/eeprom.bin`).

```bash
export CARGO_TARGET_DIR=target/ci1100
cargo +1.100.0 build --release -p nord-core --bin ns4 && cargo +1.100.0 build --release -p nord-tools --bin lle_golden
# 1) who reads the block, and when its words change (install run of the all-stops variant, note 60)
NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 \
  NS4_LLE_DM_RWATCH=pno1:C2C2C:17:3000000 NS4_LLE_DM_RWATCH_FILE=rw.txt \
  NS4_LLE_DM_TRACE=pno1:C2C2C:17 NS4_LLE_DM_TRACE_FILE=tr.txt \
  lle_golden --dir $D1 --scenario pno-key --ticks 12000 --wav out    # eeprom-organ.bin from tools/make_program_eeprom.py
sharc-disasm $D1/PNO/core1_sram.bin 0x2459A0 0x245B50                  # byte offset = 2 x pc
# 2) the poke grid: 10 programs x notes 48, 60, 72 x 7 sets (E0 BLK TAB C5A D76 REST ALL), 6 worker lane copies
uv run python tools/organ_farfisa_poke.py run --lle $CARGO_TARGET_DIR/release/lle_golden \
  --lle-dir-prefix $D --reference .reference --work .reference/work_poke --out rows.jsonl --workers 6
uv run python tools/organ_farfisa_poke.py pokes ALL     # the NS4_LLE_DM_POKE text of one set
uv run python tools/organ_farfisa_poke.py report rows.jsonl --grid docs/research/data/organ-level-farfisa-grid.json
# 3) organ-only Pipe: derived programs, then the census (plain run) for each note
ns4 store-program ".reference/programs/Program/Bank D/Rehearsal Pipes.ns4p" .reference/programs_var/OrganOnly/RehearsalPipes.ns4p --organ-only
uv run python tools/organ_level_census.py --plain-lle --ns4 $CARGO_TARGET_DIR/release/ns4 --lle $CARGO_TARGET_DIR/release/lle_golden \
  --lle-dir $D --base-eeprom $D/arm/eeprom.bin --programs-root .reference/programs_var/OrganOnly --work .reference/work \
  --entry RehearsalPipes.ns4p --ticks 12000 --note 48 --velocity 100
```

The poke text writes the word values of the all-stops Farfisa II (`REF` in the tool, read from its `*_pno1_posts.txt`, identical at notes 48, 60, 72) at ticks 400, 800 and 1200: after the ARM post (tick 322) and before the key (tick 1500). Controls: the all-stops variant of Farfisa II moves by 0.000 dB under every set; two cells re-run with the committed tool match the exploration runs bit for bit (lane and host).

## 3. What is and is not established

- The poke is causal on the lane side: changing only these words changes the lane level, and 21 words make 24 variant cells identical to 0.00 dB. It does not say what the ARM computes: the writer of the words (which ARM code turns drawbars and tabs into them) is **not** located. The ARM store watch (`NS4_LLE_ARM_WWATCH`) is armed only for the FX install and was not used for the tone-chip posts.
- `REF` holds 21 runtime word values read from a local lane run (derived numbers of a program's own posts, not firmware bytes, code or a table of the image; D20 and D128 checked, `check_fw_derived.py` passes unchanged).
- The words are the reference program's, so "share" is the effect of replacing a registration by the all-stops one, not a fitted law. Family offsets (Tiny Transistor against Farfisa II at the all-stops registration: 6.3 dB at note 48, 1.2 at 60, 1.6 at 72) come from words outside this set and are not explained.
- The Pipe rows are three notes at velocity 100 on four programs; `--organ-only` is a derived-program edit, the factory programs are not changed. The `-5.0` is conditional on the swell term (finding 6).
- The reads at pc `0x121091` (203,983, about 17 per tick over 12,000 ticks) are a walk over all 17 words each tick; the instruction there was not decoded (the disassembly at that address shows a poll loop, so the recorded pc may be the following fetch).

## Implications

- A native Farfisa level port should use a **tab-weight stage** (the six `0xC2CCE..0xC2CD3` tab weights, 0.75 per enabled tab, with the `0xC2D5A` and `0xC2D76` words), not a bus gain and not the `0xC2C2C` block. A gain cannot fit: the lane differs by drawbar by up to 24 dB where the native is flat.
- Retire the "co-varies with the register, cause untested" wording for the three ranges (lane-side cause shown); for the block say: it alone moves the lane by -0.97 dB on average, and it contributes in combination (the last 2 dB).
- Do not apply `LEGACY_BUS_OVER_UNIT` as a Pipe correction on organ-only renders. The remaining organ-only gap is -5.0 dB (or -0.9 dB without the swell term) and is a separate, smaller question.
- In the four Pipe programs the native Synth layer adds 10 to 25 dB over the native organ alone (+16.7, +20.3, +18.4, +6.7 dB all-layers against -5.0, -5.0, -5.2, -3.8 organ-only at note 60): that was the earlier "gap", and it belongs to the synth lane comparison.

## Follow-ups

1. Locate the ARM code that writes the 21 words (arm a store watch on the tone-chip post path at pass 291, per drawbar and tab), then fit the tab law on the 10 programs (n = 10, so check on factory programs only).
2. Pipe: poke the swell word on the Pipe lane to see whether the 4.15 dB term applies; then the weight scale (where the 0.08 sits against the lane).
3. Hardware clip of a single Farfisa tab and of one Pipe program to say which side is right where the two differ.
4. Decode the instruction at pc `0x121091` (the per-tick walk over the block).
