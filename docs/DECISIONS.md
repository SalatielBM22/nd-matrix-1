# Architectural Decisions

One file per decision, in [decisions/](decisions/). This page is static: no decision or index row goes here.

Each decision records **Context, Decision, Why, Alternatives, Impact**, plus **Status** (`proposed`, `accepted`, `superseded`, `rejected`) and **Decided by** once decided.

## Index

Build it on demand:

```bash
python tools/decisions_index.py
```

## Adding a decision

1. Open the pull request first. Its number is the decision number.
2. Create `docs/decisions/D<PR number>-short-slug.md`, starting with `### D<PR number>. Title`.
3. A second decision in the same PR takes a letter: `D<PR number>a`, `D<PR number>b`.

`python tools/check_decisions.py` checks the files. On a pull request, CI also fails a new file that is not named after that PR.
