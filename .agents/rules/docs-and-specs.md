# Docs and specs

- `docs/PRD.md` scope, `docs/ROADMAP.md` phases, `docs/ARCHITECTURE.md` architecture, `docs/specs/<topic>.md` subsystem design, `docs/decisions/` decisions (one file each), `docs/OPEN-QUESTIONS.md` unknowns, `docs/research/` findings.
- Behaviour, binary layout, DSP equation, or interface change → update the spec in `docs/specs/` in the same PR/commit.
- Every decision: **Context, Decision, Why, Alternatives, Impact**, **Status** (`proposed`/`accepted`/`superseded`/`rejected`), **Decided by** once decided.
- Answered open question → remove it from `docs/OPEN-QUESTIONS.md` and record the answer in `docs/decisions/` or the relevant spec.
- Research files start with: Checked date, Sources, Question; end with Implications and Follow-ups.
- Keep `docs/ROADMAP.md` checkboxes (`- [ ]` / `- [x]`) in sync with delivered code and tests.
- Write directly: tables, concrete equations, byte offsets, short sentences, no filler.
- **Decision numbers:** a new decision takes its pull request number (open the PR first) and its own file, `docs/decisions/D<PR>-short-slug.md`, starting with `### D<PR>. Title`. A second decision in the same PR is `D<PR>a`. Never add a decision or an index row to `docs/DECISIONS.md`; `python tools/decisions_index.py` prints the index. Existing numbers and files stay.
