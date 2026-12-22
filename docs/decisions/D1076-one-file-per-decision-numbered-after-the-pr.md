### D1076. One file per decision, numbered after the pull request

- **Status:** accepted 2026-12-22
- **Decided by:** owner, 2026-12-22
- **Context:** about ten open PRs each edited the index table and the end of `docs/DECISIONS.md`, so every merge made the others conflict. Reserved numbers also collided ([D420](D420-the-decision-log-and-bean-front-matter-are-checked-in-ci.md)).
- **Decision:** each decision is a file in `docs/decisions/`. A new one takes its PR number (`D<PR>`, then `D<PR>a`). No index is committed; `tools/decisions_index.py` prints it. This replaces the single-file layout and number reservation behind D420.
- **Why:** two PRs then never write the same line or claim the same number.
- **Alternatives:** a committed generated index (every PR would still edit it); keep one file with a merge driver (GitHub does not run custom merge drivers).
- **Impact:** `tools/check_decisions.py` reads the directory and checks links; on a pull request, CI also fails a new file that is not named after that PR; `--against-open-prs` is gone. Existing numbers are unchanged, including the duplicates D313 and D314.
