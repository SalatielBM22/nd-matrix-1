### D481. Switching the FX rate match parks the converters instead of rebuilding them

- **Status:** accepted 2026-12-22 (renumber on merge; D480 to D489 were given for this task, D480 is in the sibling PR). Output unchanged.
- **Decided by:** task from the repository owner (remove worst-block spikes on the audio thread, issues #654 and #691).
- **Context:** The firmware panel's preset buttons send `SetFirmwareOptions` / `LoadJob::Firmware`, applied on the audio thread. A change of `fx_rate_match` dropped or built two `RateMatch` converters per chain, sinc kernel tables included (56 allocator calls per switch, counted over the seven chains).
- **Decision:** `set_fx_rate_match(false)` moves the converters aside; `true` moves them back with the stream state cleared, and builds them only if none exists for the chain's host rate.
- **Why:** A button press must not allocate or compute tables in the callback.
- **Alternatives:** apply the options on a helper thread (rejected: the rest of the options are plain stores and belong between blocks); never drop them and keep a flag (rejected: every render site reads the `Option`).
- **Impact:** `fx/mod.rs`, `fx/fw_rate_match.rs`, `render_opts_fx_rate.rs`, `tests/no_alloc_rate_match_toggle.rs`. A chain that switched the match off keeps the converter memory.
