### D25. The organ output level law; Pipe takes it by default, B3Wheels, Vox and routing stay opt-in

- **Status:** accepted 2026-11-13
- **Decided by:** Yuri Olive (PR for `feat/organ-output-level-law`; evidence [organ-output-law](../research/organ-output-law.md))
- **Context:** Vox needed +14 dB, B3 +9.3 dB (drive fixed) and Pipe +14.4 dB (legacy bus) for the video level; the Vox gain word `0x3F1EB100` was assumed to follow the layer level.
- **Decision:** One law `K * swell_word * level^2` (`organ/output_level.rs`). Swell word `520 v^2 2^-23` (sender `0xC0223B90`, default pedal 100 = 0.6199) and layer level `(v / 127)^2` (handler `0xC011AB8C`) are VERIFIED from the firmware; `K = 2.8` is EMPIRICAL (three clips). `OutputLevel::ModelDefault` applies it to Pipe on the firmware bank; `--organ-level legacy|firmware` overrides. The program rotary drive is imported as `preset / 10` (firmware `v / 127`). B3Wheels, Vox and `FirmwareRouting` stay opt-in.
- **Why:** Pipe meets the bar (oracle lines 0.00 dB, RMS +3.3, crest -0.4, sub +1.3, mid +0.7 dB; score 4.95 to 3.25). B3Wheels fails the oracle criterion (2 start-phase lines) and presence (-19.9 dB); Vox fails mid (+7.6 dB) and the 1.5 to 8 kHz bands; routing has an EMPIRICAL zone table.
- **Alternatives:** Fit one gain per model (rejected: hides the structure); flip B3 and Vox on RMS alone (rejected: D22 criteria).
- **Impact:** `render_hash` `c7f06ca7...` unchanged (the dump has no Pipe layer or program rotary). Program renders change: rotary drive 10 times lower in the engine unit, Pipe level.
