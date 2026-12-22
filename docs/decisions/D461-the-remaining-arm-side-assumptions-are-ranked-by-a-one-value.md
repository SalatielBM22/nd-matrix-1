### D461. The remaining ARM-side assumptions are ranked by a one-value sensitivity run; no default changes

- **Status:** accepted (renumber on merge). No default changes.
- **Decided by:** research task (audit rows A01, A03).
- **Context:** Many harness values have no source. Their tags do not say which of them can change what the lane computes.
- **Decision:** Keep them `ASSUMED`. Rank them with `tools/lle_sensitivity.py` (one change, rebuild, compare digests) and count stub hits (`Machine::stub_report`, printed by `arm-poll-census`). The values that move the lane get an open question (OQ84, OQ85, OQ47, OQ51).
- **Why:** A measured delta says where evidence is worth getting; a value picked to look plausible would not.
- **Alternatives:** Environment flags for each value (rejected: more default-path code for a one-off measurement).
- **Impact:** `tools/lle_sensitivity.py`, `machine/stubs.rs`, `arm_poll_census.rs`, [data](../research/data/lle-sensitivity-v168.tsv).
