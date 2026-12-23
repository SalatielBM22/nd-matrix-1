### D495. Firmware swell, MIDI volume and pitch bend laws, opt-in

- **Status:** proposed 2026-12-22 (renumber on merge). No default changed by this decision. **Update 2026-12-22:** the owner approved promoting verified opt-ins; the Volume law is now the default (`--legacy-volume-law`, `--legacy-all` restore linear). Swell and bend stay opt-in (unverified parts).
- **Context:** Several pedal and stick laws of the native core were `ASSUMED`. The ARM computes some of them ([arm-control-laws](../research/arm-control-laws.md)).
- **Decision:** Add `ControlLaws` (all off) with `--firmware-swell-law` (word `520 v^2 / 2^23`, B3 bleed), `--firmware-volume-law` (dB-linear between 9 knots) and `--firmware-bend-law` (whole cents, floor). Not part of `--firmware-all`. Half pedal band, output trim, Program Levels range and the Aux KB exponents stay `ASSUMED`.
- **Why:** The swell word and `CC7` are bit exact or within 2e-6 dB on the firmware run (that `CC4` reaches the B3 word `0xB44CD` is `ASSUMED`); defaults move only with owner approval (D22).
- **Alternatives:** Flip the defaults now (rejected: owner decision, up to 20 dB of change); commit the 128-entry volume table (rejected: D128, the knot law is enough); a scalar B3 floor (rejected: 1.3 dB error).
- **Impact:** `engine/control_laws.rs`, `render_opts.rs`, `tools/arm_control_laws.py`, [midi-and-control](../specs/midi-and-control.md), [organ-engine](../specs/organ-engine.md), [OPEN-QUESTIONS](../OPEN-QUESTIONS.md), [ROADMAP](../ROADMAP.md). `render_hash` unchanged.
