### D466. The B3 Bass stage follows drawbars and percussion harmonic; `G` stops halving after three steps

- **Status:** proposed 2026-12-22 (renumber on merge). No default changes.
- **Decided by:** task (ROADMAP 7b.3 B3 Bass item); owner decides any default (D22).
- **Context:** The opt-in Bass stage wrote the `888888888` key tables for every registration, and its `G = phi(S)` halved without limit.
- **Decision:** The stage takes window words and `S` steps per drawbar footage (firmware drawbar law) and window 2 per percussion harmonic, from ARM captures ([bass-fw-keys.csv](../research/data/bass-fw-keys.csv), [bass-voice-perc3.csv](../research/data/bass-voice-perc3.csv)); `phi` stops halving at `2^-3` in both firmware organ stages. Evidence: [organ-bass-key-tables](../research/organ-bass-key-tables.md).
- **Why:** The mixed registrations equal the ARM run word for word; the capped law matches `DM 0xB44C9` to 3.6e-7 over 85 keys where the old one was 0.008 off.
- **Alternatives:** Capture every registration (rejected: 9^9 settings, and the law is exact); run the ARM key-down at render time (rejected: no ARM in the native core); also follow percussion on, speed and level (rejected: they do not change the key-down words).
- **Impact:** `organ/b3_fw_keys.rs`, `b3_bass_stage.rs`, `b3_bass_voice.rs`, `b3_bass_state.rs` (now test only), four tools and tests, spec, research. `--b3-bass-processor on` changes at registrations other than `888888888`; `--b3-processor on` changes only for chords past `S` = 2; default renders and `render_hash` unchanged.
