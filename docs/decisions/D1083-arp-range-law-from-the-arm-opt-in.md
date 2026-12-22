### D1083. The arpeggiator RANGE pool is a note count, read from the ARM; opt-in `--synth-arp-range-law`

- **Status:** proposed 2026-12-22
- **Decided by:** the task of the parent session; owner to confirm and to decide the default flip.
- **Context:** The firmware walk (D166, default) sizes its pool with `firmware_span`, a semitone span interpolated between 14 ARM captures (`ASSUMED` between them). Evidence [arp-range-law](../research/arp-range-law.md).
- **Decision:** (1) With `k = min(raw / 8, 12)` the pool is `k / 4 + 1` whole octaves of the held chord and then its lowest `k % 4` notes one octave higher, `VERIFIED` by the top note on all 128 raws and by the whole set of played notes in 18 chord cases. (2) `SynthLayer::arp_range_law` (`--synth-arp-range-law`) plays it; the default keeps the interpolated span. (3) The nine Master Clock divisions equal the ARM grid tables, and tags already settled by D237 / D276 are corrected.
- **Why:** The law is exact and reproducible, but it changes which notes play for some programs, so the default waits for the owner.
- **Alternatives:** Flip the default now (rejected: audible change); refit the span knots (rejected: no semitone span reproduces chords of different sizes).
- **Impact:** `synth/arp_pool.rs`, `synth/arp.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, `tools/arm_arp_range.py`, `tools/arp_grid_tables.py`, spec `synth-engine.md`. Not covered: RANGE steps the engine's own nine detents (`arp_order.rs`) still use.
