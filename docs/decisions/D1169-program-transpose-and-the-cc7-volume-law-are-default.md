### D1169. Program Transpose and the CC7 volume law are default

- **Status:** accepted 2026-12-22.
- **Decided by:** owner ("promote the verified opt-ins").
- **Context:** Both laws were opt-in and verified against the firmware: program Transpose by ARM recall ([D1111](D1111-program-transpose-on-load-is-opt-in.md)), the MIDI Volume taper against the ARM words ([D495](D495-firmware-swell-midi-volume-and-pitch-bend-laws-opt-in.md)).
- **Decision:** Both are on by default. `--legacy-program-transpose`, `--legacy-volume-law` and `--legacy-all` opt out.
- **Why:** D22 asks for verification and the owner's approval; neither switch is exercised by the hardware clips.
- **Alternatives:** Also flip the arp RANGE law (held: under change, OQ71), `--synth-stage3` (worse on its only clip), swell and bend (unverified parts).
- **Impact:** `CC7` at half travel is about 6.6 dB quieter; a Swell pedal in Volume function follows the same law (`ASSUMED` for the jack). Programs with Transpose enabled load transposed. `render_hash` unchanged.
