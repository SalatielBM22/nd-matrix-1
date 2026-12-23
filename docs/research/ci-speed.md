# CI speed

Checked: 2026-11-29.
Sources: main CI run 46196381317 (job logs, per-binary `finished in` lines); PR #741 CI runs 46210498040 and 46212986127; the temporary "CI speed probe" run 46210498055 (old, new and new-lines side by side on the same runners at the same time; workflow removed before merge); local timing on a 4-core Linux host with `cargo test` and `cargo nextest 0.9.152`; `cargo test --unit-graph`; `Cargo.toml` profiles; `.github/workflows/ci.yml`; [D272](../decisions/D272-ci-runs-dependencies-at-opt-level-2-with-line-tables-only.md).
Question: why does the Rust CI job take 11 to 20 minutes per OS, which changes shorten it without removing a test, a lint or a fuzz case count, and what does each change save?

## Profile of main (run 46196381317)

| Step (seconds) | Ubuntu | Windows | macOS |
|---|---|---|---|
| Job wall | 854 | 1187 | 685 |
| `cargo clippy` | 26 | 56 | 27 |
| `cargo test`, compile | 177 | 323 | 162 |
| `cargo test`, run (sum of `finished in`) | 544 | 585 | 388 |
| Bundle step | 44 | 88 | 45 |
| Post cache save | 13 | 67 | 23 |

Three lib test binaries are 59 to 78% of the run: nord-arm 201 / 255 s, nord-gui 182 / 149 s, nord-sharc 59 / 98 s (Ubuntu / Windows). `cargo test` runs binaries one after another, so a few long tests set the pace: nord-arm's differential sweeps (33 to 43 s each) and nord-gui `full_panel_click_probe` (72 s on one thread), which drives egui frames with every dependency built at opt-level 0. About 100 test binaries (one per `src/bin/*.rs`) are also linked with full debuginfo.

Jobs also waited 2 to 5 minutes for a runner (created 22:23:04, started 22:25 to 22:28): the runner pool is shared by all open PRs, so more jobs per run is not free of wall-time cost even though a public repository pays no minutes.

## What was tried (local, 4-core Linux, same method, warm dependencies)

| Variant | Warm workspace compile | Lib test run | Sum |
|---|---|---|---|
| Baseline (D259: nord-core, nord-sharc, nord-arm at opt-level 1) | 157 s | 341 s | 498 s |
| Dependencies at opt-level 2 | 179 s | 189 s | 368 s |
| Dependencies 1, plus nord-gui, nord-plugin, nord-lle at 1 | 218 s | 194 s | 412 s |
| Dependencies 2, plus nord-gui, nord-plugin, nord-lle at 1 | 225 s | 147 s | 372 s |
| Dependencies 2, gui group at 1, emulator crates at 2 | 243 s | 153 s | 396 s |
| `cargo nextest run` instead of `cargo test` (same binaries) | n/a | 167 s vs 153 s | no gain |

Wall times on this host vary by 20 to 30% between identical runs, so a difference under about 10% is not claimed. All variants ran 6844 tests, 0 failed, 10 ignored (the same 10 as before). Opt-level for the workspace crates beyond D259 gave nothing once dependencies are optimized, so only the dependency override was kept.

## Cold CI numbers on the real runners (probe run, empty cache for each variant, seconds)

| | Ubuntu compile + run | Windows | macOS |
|---|---|---|---|
| old (dependencies opt-level 0, full debuginfo) | 249 + 464 = 713 | 383 + 439 = 822 | 400 + 484 = 884 |
| new (dependencies opt-level 2) | 547 + 250 = 797 | 812 + 322 = 1134 | 569 + 217 = 786 |
| new + `line-tables-only` (adopted) | 353 + 180 = 533 | 702 + 283 = 985 | 362 + 181 = 543 |

With an empty cache opt-level 2 alone is slower on Ubuntu (+84 s) and Windows (+313 s). It pays through the cache, which holds the optimized dependencies between runs, and with line-tables-only. Test counts were equal in all variants on all OSes.

## PR #741 final head 124bb4bf, run 46212986127 (cache restored from the first run of the branch, a partial hit because the debuginfo setting changed the key)

| Job wall (seconds) | Main | PR | Change |
|---|---|---|---|
| Ubuntu Rust job | 854 | 692 | -19% |
| Windows Rust job | 1187 (with bundle) | 886 | -25% |
| macOS Rust job | 685 | 327 | -52% |
| Whole run, queue to last job | 1399 | 907 | -35% |

Steps of the PR run: clippy 132 / 206 / 75 s (Ubuntu / Windows / macOS), `cargo test` 498 / 597 / 218 s. The bundle jobs run in parallel and are off the critical path: 256 / 302 / 352 s. Clippy is slower than on main in this run because its dependency artifacts were not in the restored cache; that step is the one a warm cache shortens most.

## PR #741 head 8deaf473, run 46214562041 (cache hit on this branch's own cache, same key; best case)

| Job wall (seconds) | Main 46196381317 | PR run with warm branch cache | Change |
|---|---|---|---|
| Ubuntu Rust job | 854 | 392 | -54% |
| Windows Rust job | 1187 (with bundle) | 433 (bundle is a parallel job) | -64% |
| macOS Rust job | 685 | 225 | -67% |
| Whole run, queue to last job | 1399 | 491 | -65% |

| Step (seconds) | Ubuntu | Windows | macOS |
|---|---|---|---|
| `cargo clippy` | 21 | 41 | 17 |
| `cargo test` (compile + run) | 305 | 346 | 176 |
| Bundle job (own runner, parallel) | 70 | 154 | 52 |
| Post cache save | 0 | 0 | 0 |

Main's `cargo test` step was 722 / 911 / 552 s, so the test step fell 58% / 62% / 68%. All three Rust jobs, all three bundle jobs, Python, license, notice, DCO and `CI result` passed. Caveat: the cache was written by this branch, not by `main`; a PR against a `main` whose cache was written by the new profile should restore the same artifacts, but that is not measured.

**Not measured:** a steady-state run, meaning a pull request against a `main` whose cache was written by the new profile and the new key. The first `main` run after merging writes that cache, and its numbers, and the numbers of the first PR run after it, belong in the follow-ups. Costs: the repository is public, so hosted runners are free. Weighted minutes (Linux 1x, Windows 2x, macOS 10x) were 20 / 20 / 12 on main and 25 / 21 / 12 on the final head with all three bundles cold; a steady-state PR bundles on Ubuntu only and is expected to cost less, which is not measured.

## What each change does

| Change | Effect (evidence above) |
|---|---|
| Dependencies at opt-level 2 | Test run -45% locally (341 s to 189 s); cold build slower, warm workspace build +22 s |
| `CARGO_PROFILE_DEV_DEBUG=line-tables-only` (CI only) | Cold compile 547 to 353 s Ubuntu, 569 to 362 s macOS, 812 to 702 s Windows; test run also shorter on all three |
| Cache saved only on `main` | A PR run no longer saves a cache that only that PR reuses, and no longer pushes `main`'s entries toward the 10 GB limit; Windows post-cache step was 67 s on main |
| Bundle as its own job | Cannot consume the test job's timeout; Windows and macOS bundle only on `main`, tags, or paths that can change bundling |
| `changes` job | A pull request that only edits `docs/**/*.md` or root Markdown skips the Rust jobs (not run on GitHub yet; unit-tested in `tools/tests/test_ci_changes.py`, including a rename out of Rust code) |
| `ci-result` | One check for branch protection; none is configured on `main` today (the branch-protection API returns 404 and there are no rulesets) |

Kept as they were: fmt and clippy on all three OSes (there is `cfg(windows)` and `cfg(macos)` code in nord-gui, nord-plugin and nord-core), every test, fuzz case counts, DCO, the Python and ratchet job, the license and notice jobs. Linux already links with lld by default in this toolchain, so no linker change was made. `timeout-minutes` on Windows is 30 as a margin only.

## Implications

- The test binaries are bound by dependency code compiled without optimization and by debuginfo, not by the emulator crates.
- A cold cache is expensive: after a `Cargo.lock` change or a cache eviction the first run pays the optimized dependency build once.
- A docs-only change cannot be fully classified by extension: Rust tests read `docs/research/data/**`, `docs/research/sharc-*/**`, `docs/gui-testing.md`, `docs/guides/commands.md` and `.beans/`, so those always run the Rust jobs.

## Follow-ups

- Measure the first `main` run after merge and a steady-state PR run; replace the "not measured" rows here.
- Open a throwaway docs-only pull request to see the skip and `ci-result` on GitHub end to end. This PR cannot show it: its diff contains code, and the filter looks at the whole PR diff.
- Delete the caches the temporary probe saved (`probe-old`, `probe-new`, `probe-new-lines`, and the PR-ref caches) from the repository's Actions caches; they count toward the 10 GB limit.
- If Windows stays the longest job, try `rust-lld` as the linker there and measure.

## Release pipeline

Checked: 2026-12-23.
Sources: `gh api` run, job and step timings of release runs v0.1.9 to v0.1.16; job logs of run 51218482012 (v0.1.16); the last 300 workflow runs since 2026-12-22 (macOS jobs only); local run of both `cargo-about` 0.8.4 binaries on this repository.
Question: what sets the time from tag push to published assets, and what shortens it without changing what ships or which gates run?

### Wall time, tag push to last job

| Tag | Total (min) | macOS queue (s) | macOS build job (s) | Slowest other build job (s) |
|---|---|---|---|---|
| v0.1.9 to v0.1.11 | 13.7 to 16.5 | 5 to 73 | 742 to 776 | 706 to 919 |
| v0.1.12 | 22.1 | 229 | 559 | 821 |
| v0.1.13 | 15.2 | 172 | 488 | 703 |
| v0.1.14 | 59.0 | 1096 | 598 | 891 |
| v0.1.15 (two attempts) | 59.9 | 1205 | 938 | 1023 |
| v0.1.16 | 29.8 | 727 | 1009 | 875 |

v0.1.16 critical path: plan (queue 21 s, run 7 s), macOS queue 727 s, macOS build 1009 s, publish 13 s, verify 11 s.

### Build job steps, v0.1.16 (seconds)

| Step | Linux | Windows | macOS |
|---|---|---|---|
| Install cargo-about | 115 | 152 | 160 |
| Generate notices | 81 | 100 | 90 |
| PGO profile | 203 | 202 | 271 |
| Release build and bundle | 396 | 322 | 436 |

### cargo-about never hit its cache

Each job logged `Cache not found`, compiled `cargo-about`, then saved a cache on the tag ref, which no other tag can read. The CI notices job on `main` saves only Linux, with another path list, so its entry never matched. The release now downloads the upstream binary and checks a pinned sha256 (1 s locally on Linux). The source-built and upstream Linux binaries wrote byte-identical `THIRD_PARTY_LICENSES.html` (348954 bytes); Windows and macOS binaries were checked against their published digests only.

Saving: 115 to 160 s per job on v0.1.16 is the measured cost removed. The effect on the total is an estimate (about 2.5 min) until a release or dry run uses the new step.

The `Swatinem/rust-cache` step of the release also finds nothing (`No cache found`, nothing writes its key). It costs about a second and is left alone.

### macOS queue

In the 300-run sample, `main` push jobs waited a median of 2.9 h (Rust) and 2.4 h (bundle) for a macOS runner, pull request jobs 18 and 27 min, and at most 4 macOS jobs of this repository ran at once. macOS busy time: Rust jobs 89 (main) + 239 (PR) + 11 (tag) min, bundle jobs 57 min, release 17 min. `main` runs are never cancelled, and a `v*` tag push runs all of CI again on a commit `main` already runs.

### Proposed, not implemented (owner decides)

| Proposal | Saving on tag to publish (estimate unless said) | Cost or risk |
|---|---|---|
| Require the pre-tag dry run only when release or packaging files change | About 14 to 40 min of lead time before the tag | A dependency change can break packaging unnoticed until the tag |
| Drop or shrink PGO ([D1127](../decisions/D1127-release-binaries-use-pgo.md)) | 3.4 to 4.5 min of training, plus part of the build | Changes the shipped binaries |
| Larger or paid runners | Not measured | Money |

### macOS scope (implemented 2026-12-23, owner request)

Pull requests run no macOS job. A push to `main` runs the macOS tests when crates, vendor, manifests, cargo or CI configuration or files that Rust tests read changed, and the macOS bundle on the bundling paths (`tools/ci_changes.py`, [D1249](../decisions/D1249-faster-releases-less-macos-and-lighter-tag-ci.md)). Replayed over the last 200 first-parent commits of `main`: macOS tests would still run on 175 and the bundle on 132. So most of the saving is on pull requests, whose test jobs alone were 239 of the roughly 413 macOS busy minutes in the sample above. The effect on queue time is not measured; a `v*` tag runs whatever did not pass on `main` for that commit.

A `v*` tag now skips the jobs that already passed on `main` for the same commit. It only helps when the tag is pushed after the `main` run finished: v0.1.16 was tagged 5 minutes after the merge, while `main` was still running.
