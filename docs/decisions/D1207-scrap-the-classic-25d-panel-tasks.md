### D1207. Scrap the classic 2.5D panel tasks

- **Status:** accepted 2026-12-22
- **Decided by:** the owner, in chat 2026-12-22
- **Context:** Commit 6556cf61 removed the classic 1:1 panel and moved the plugin to the Modern UI. Fourteen open beans still targeted that panel or had ticked criteria about code that no longer exists.
- **Decision:** Scrap `ns4-0sud`, `ns4-9h25`, `ns4-z6fi`, `ns4-hcuh`, `ns4-irgv`, `ns4-jpgx`, `ns4-vip1`, `ns4-ojc9`, `ns4-uzg7`, `ns4-9nj8`, `ns4-77s9`, `ns4-bjvn`, `ns4-otuf` (piano section renderer) and `ns4-7cv6` (golden-image harness). The epic `ns4-xc5n` stays open for its other children (parameters, plugin, performance).
- **Why:** The renderer these tasks extend is gone, so they cannot be completed as written.
- **Alternatives:** Re-scope them for the Modern UI (rejected by the owner).
- **Impact:** `.beans/`, [ROADMAP](../ROADMAP.md). No source changes. Anything still wanted from them (for example the Program preset id, or issue #592) needs a new bean.
