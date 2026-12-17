# Docs and specs

- `docs/PRD.md` scope, `docs/ROADMAP.md` phases, `docs/ARCHITECTURE.md` architecture, `docs/specs/<topic>.md` subsystem design, `docs/DECISIONS.md` decisions, `docs/OPEN-QUESTIONS.md` unknowns, `docs/research/` findings.
- Behaviour, binary layout, DSP equation, or interface change → update the spec in `docs/specs/` in the same PR/commit.
- Every decision: **Context, Decision, Why, Alternatives, Impact**, **Status** (`proposed`/`accepted`/`superseded`/`rejected`), **Decided by** once decided.
- Answered open question → remove it from `docs/OPEN-QUESTIONS.md` and record the answer in `docs/DECISIONS.md` or the relevant spec.
- Research files start with: Checked date, Sources, Question; end with Implications and Follow-ups.
- Keep `docs/ROADMAP.md` checkboxes (`- [ ]` / `- [x]`) in sync with delivered code and tests.
- Write directly: tables, concrete equations, byte offsets, short sentences, no filler.
- **Reserving a decision number:** run `git fetch origin`, read the highest `### D<n>` in `origin/main:docs/DECISIONS.md` and in every open PR (`gh pr list --state open`, then `git diff origin/main...<branch> -- docs/DECISIONS.md`), and take the next free number. Parallel PRs still collide, so write `renumber on merge` in the Status line, and re-check the number after every merge of `origin/main` into the branch. If two PRs landed the same number, the one merged first keeps it; the other renumbers its title, index row (anchor `#d<n>-...`), specs, research, beans, code comments and test names, using `git grep` limited to that decision.
