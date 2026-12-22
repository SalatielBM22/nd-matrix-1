### D364. Opt-in SPORT audio DMA with the global core memory view, and `--sc57x` in `sharc-org`

- **Status:** accepted (renumber on merge; D364 unique among main and open PRs at 2026-12-21, D374 the highest on main). No default or native-core changes.
- **Decided by:** research task (SHARC peripheral follow-up).
- **Context:** The eight SPORT DMA channels were register-only in `Sc57x`; D353 shows the PNO core 2 transmit and FX receive descriptors (2D, `x=2 xmod=0xA0 y=40 ymod=-0x9C` and `xmod=0x800000`) address both cores' data memory through the global `0x28xxxxxx` byte view. `sharc-org` had no peripheral models.
- **Decision:** `periph/sport.rs`: `Sport` word queues, `global_to_dm`, `Sc57x::enable_sport_dma` / `sport_clock` (one work unit per enabled channel per clock), `Core` wrappers, and `sharc-org --sc57x CORE [--l2 ..] [--sec-raise ID] [--spi2-rx ..] [--sport-dma]` (clock after every pass, report the transmitted words). Default off.
- **Why:** shows that the descriptors the firmware writes move the words D353 expects (80 interleaved words per unit; receive split between the two cores) without a hand-written copy.
- **Alternatives:** wire-clock pacing (not measurable here); LLE engine link chip to chip (follow-up, needs `sc57x` on LLE chips).
- **Impact:** `nord-sharc` periph and the `sharc-org` binary; defaults and digests unchanged.
