### D429. Library flash reads report I/O errors, `checked_add` for the word end

- **Status:** proposed (renumber on merge; numbers D425 to D429 assigned by the main session (2026-12-21)).
- **Decided by:** research/implementation task (`claude/inspiring-keller-1siia6`); no default changes, so no owner approval needed.
- **Context:** `ByteSource::read_at` swallowed an I/O error as 0 bytes and `flash_backing.rs` computed `at + 2` unchecked; the tests of `library_flash.rs` (569 lines) broke the 400 line rule.
- **Decision:** `read_at` returns `io::Result<usize>`; `DiskSource` returns the raw result; `LibraryFlash::archive_byte` counts a failed read (`io_errors()`), logs the first with `eprintln!`, serves erased bytes, and does not cache the failed read; `at.checked_add(2)`; tests moved to `library_flash/tests.rs`.
- **Why:** A silent 0 looks like end of file and hides a bad disk; the cache must stay clean so a retry works.
- **Alternatives:** Panic on I/O error (kills a long boot); keep the silent 0 (hides faults).
- **Impact:** `library_flash.rs` (387 lines), `library_flash/tests.rs`, `flash_backing.rs`. Tests: failed read counted and not cached, end of file not counted, top-of-address-space word read (cannot fail on 64 bit, so it is a guard, not failing-first).
