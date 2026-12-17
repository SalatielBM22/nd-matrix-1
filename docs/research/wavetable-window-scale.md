# Why 5 wavetable / SUPER programs read +14 dBFS in the PNO core 2 window (bean ns4-8lfz)

- **Checked:** 2026-12-16 (commit `952fcf094`)
- **Sources (local, never committed):** `target/fw_unpacked` OS v1.66, `target/PNO/core2_sram.bin`, `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; `tools/arm_dsp_live.py --capture-tap` (live ARM + SHARC, key 60 velocity 100, 1,500 ticks; Gravity Whl 16,000 ticks as an arp program); [chain-tap-census](chain-tap-census.md) CSV on branch `research/chain-tap-census`. No firmware bytes or audio are committed.
- **Question:** the census shows Dance Lead, Gravity Whl, Super Org Punch, Scream Lead AT and Shiny Synth Keys at +14.2 to +14.9 dBFS on the `PNO2` window `0xC1F89:8:1`. Does the L2 wavetable forward (D170) skip a scale, or does the window see pre-gain words?

Tags: **EMPIRICAL** (3 live runs plus the census CSV, one note).

## 1. Short answer

| Finding | Evidence | Tag |
|---|---|---|
| The census statement "the rest stay under +4" is too narrow. In the CSV, **10 programs** read +8.1 to +14.9: the exact 10 synth programs whose ARM stream uploads a per-program wavetable to the L2 window (SUPER 2..4 or WAVETABLE, [silent-programs](silent-programs.md) s4). Every other synth program reads at most +6.0 (`Silent Upright`; the next is +3.5) | `chain-tap-census.csv`, `tap_db` of the `pno2` rows | EMPIRICAL |
| The forward is not the cause: `Router.forward_l2` pokes the ARM word as sent (D170); nothing is scaled and the same path serves the programs that read normally | `tools/arm_dsp_route.py` | EMPIRICAL (code read) |
| The window is the oscillator-stage record **before the filter, the layer gain and the FX**, so a level there is a stage level, not a program level (D170, [host-scale-taps](host-scale-taps.md) s2b) | tap definition | EMPIRICAL |
| **SUPER 2..4 (Dance Lead):** the words carry a large DC term. Window frames: mean `+1.63`, AC peak `1.63`, AC rms `0.38`, absolute peak `2.78` (`+8.9` dBFS, `+14.9` with the +6.02 dB DAC convention). Smooth Lead (saw, reads normally): mean `0.003`, peak `0.449`, rms `0.126` | live run, window lane 0 | EMPIRICAL |
| **WAVETABLE (Gravity Whl):** zero mean, rms `0.43` (Smooth Lead `0.126`, +10.6 dB), and the peak `2.78` is the **first frame** of the note (`0.058, 2.78, 2.42, 1.69, -0.004 ...`): a table onset transient, 5 frames wide; after the first 8 frames the peak is `2.22` | live run | EMPIRICAL |

**Rule:** the +14 dBFS is the census peak of the pre-filter stage record for the two stage families that read the wavetable. SUPER 2..4 adds a unipolar DC (the filter and the downstream DC block remove it, so DC is not audio level); WAVETABLE has a larger word scale and an onset spike. Neither is a word above unity at the output (native whole-render peaks of the 5 are -14.4 to -27.7 dBFS, no program clips, [chain-tap-census](chain-tap-census.md) s1). No forward or scale bug was found, so **no code changed and no default moves**.

## 2. What is not settled

The native stage model (`fw_stages/words.rs`, `p_stage_words.rs`, SUPER 2..4 and WAVETABLE rows) was not compared word for word with the window: that needs the P-block words of these two stage families, which stay `ASSUMED` (D303: `1, 1` / `0.5, 0.5`). The 10 dB rms excess of Gravity Whl against the saw is a statement about the stage record; whether the native record is also 10 dB above the saw is untested here.

## Implications and follow-ups

- Do not read the `pno2` tap as a level for these 10 programs (add them to cause 3 of the census: tap scale, not engine defect).
- To close the open part: dump the native SUPER 2..4 / WAVETABLE stage output per sample with the firmware tables (`NS4_WAVE_TABLES`), remove the mean, and compare rms and the first-frame spike with `tap_db`; needs the P-block words (D62 writer for these stages).

## Reproduce

```bash
# per program (absolute C:/ paths for --chip), then read <dir>/PNO2_tap.f32 as float32, 8 words per frame
uv run --with unicorn --with capstone python tools/arm_dsp_live.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
  --eeprom target/oled/eeprom.bin --program "factory_programs/Program/Bank C/Dance Lead.ns4p" --live <sharc-live> --poll-advance 64 \
  --ns4b "<factory .ns4b>" --out out.json --chip "PNO:2=org=<abs>/target/PNO/core2_sram.bin=0xC1F89:8:1" --log <dir> --capture-tap --key-ticks 1500
```
