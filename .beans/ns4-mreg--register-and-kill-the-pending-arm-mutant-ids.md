---
# ns4-mreg
title: 'Register and kill the pending ARM mutant ids (W3-VERIF)'
status: completed
type: task
priority: normal
created_at: 2026-11-28T09:00:00Z
updated_at: 2026-11-28T09:00:00Z
parent: ns4-lle1
---

## Context
`crates/nord-arm/src/machine/sb/mutants.rs` reserved id blocks per work package, but its central `MUTANTS` listed only the native memory and flow ids (850..=893). The other sites (`mutant(<id>)`, `is_active(<id>)`, `pick(<id>,`, `m(<id>)`) kept private tables and private kill tests next to their code, so nothing proved at registry level that every consulted id is registered, unique, inside its block and killed.

## Higher Goal
The layer L5 mutation suite of the ARM0 superblock tiers (`docs/specs/arm0-superblocks.md` section 7) is a closed set: a new site without an entry, an entry without a site or a mutant no suite kills fails CI.

## Acceptance Criteria
- [x] Every consulted id is registered with a one-line description; the owning block is `block_of(id)` (DP 0..=10, MEM 100..=124 incl. RRX 124, FLOW 200..=216, XALU 300..=317 incl. MUL 314..=317, XMEM 350..=366, XCORE 400..=421 and 450..=458, PEEP 500..=566, DRV 600..=606 and 660, CACHE 650..=655, MUL 900..=907, native 800..=827 and 850..=893)
- [x] A registry-level test asserts ids are unique, ascending, inside a block and described on one line
- [x] A registry-level test asserts every site in the sources is registered and every registered id has a site
- [x] A registry-level test asserts the registry equals the union of the owners' tables
- [x] A registry-level test asserts every id lies in the range of a named kill suite that iterates its table, and runs each non-native suite by name
- [x] No mutant survives (no production logic changed)

## Out of Scope
Comparator mutants (700..=799, no site exists yet); the `run_all` oracle; production code of `stale*`, `run/` and `native/lower_*`; running the native kill suites on a non-Windows host (`native::available()` is false there).

## Summary of Changes
- `mutants.rs`: `BLOCKS`, `block_of`, registry data split into `mutants/table.rs` (245 ids, 175 without `sb-native`).
- `mutants/registry.rs`: the registry-level tests and the suite table (`SUITES`).
- `docs/specs/arm0-superblocks.md`: block map and registry contract.
