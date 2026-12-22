from __future__ import annotations

import check_decisions as cd


def body(num: str, title: str, omit: str = "") -> str:
    fields = {
        "Status": "accepted",
        "Decided by": "owner",
        "Context": "c",
        "Decision": "d",
        "Why": "w",
        "Alternatives": "a",
        "Impact": "i",
    }
    lines = [f"- **{k}:** {v}" for k, v in fields.items() if k != omit]
    return f"### D{num}. {title}\n\n" + "\n".join(lines) + "\n\n"


GOOD = (
    """# Decisions

## Index

| # | Date | Decision | Status |
|---|---|---|---|
| [D2](#d2-second-one) | 2026-12-01 | Second | accepted |
| [D1](#d1-first-one) | 2026-12-01 | First | accepted |

## Accepted Decisions

"""
    + body("1", "First one")
    + """### D2. Second `one`

- **Status:** proposed
- **Context:** c
- **Decision:** d
- **Why:** w
- **Alternatives:** a
- **Impact:** i
"""
)


def test_github_slug():
    assert cd.github_slug("D1. Rust core (a/b): `x`") == "d1-rust-core-ab-x"
    assert cd.github_slug("D9. a --flag b") == "d9-a---flag-b"


def test_clean_file_passes_and_proposed_needs_no_decided_by():
    assert cd.check(GOOD) == set()


def test_duplicate_heading():
    text = GOOD + body("1", "First one")
    assert "D1 duplicate-heading" in cd.check(text)


def test_index_row_without_heading_and_heading_without_row():
    text = GOOD.replace("| [D1](#d1-first-one)", "| [D7](#d7-x)") + body("9", "New")
    found = cd.check(text)
    assert "D7 no-heading" in found
    assert "D1 no-index-row" in found
    assert "D9 no-index-row" in found


def test_bad_anchor_and_duplicate_row():
    text = GOOD.replace("#d1-first-one", "#d1-first").replace(
        "| [D1](#d1-first) | 2026-12-01 | First | accepted |",
        "| [D1](#d1-first) | x | x | x |\n| [D1](#d1-first-one) | x | x | x |",
    )
    found = cd.check(text)
    assert "D1 bad-anchor" in found
    assert "D1 duplicate-index-row" in found


def test_missing_fields():
    for field in ("Status", "Decided by", "Context", "Decision", "Why", "Alternatives", "Impact"):
        text = GOOD.replace(body("1", "First one"), body("1", "First one", omit=field))
        assert f"D1 missing-{field.lower().replace(' ', '-')}" in cd.check(text), field


def test_letter_suffix_numbers_and_fenced_headings():
    text = GOOD.replace("| [D1]", "| [D1a](#d1a-x) | d | x | y |\n| [D1]")
    text += body("1a", "x") + "```\n### D55. fake\n```\n"
    assert cd.check(text) == set()


def test_baseline_parse_and_compare():
    base = cd.parse_baseline("# c\n\nD1  bad-anchor\nD2 no-index-row\n")
    assert base == {"D1 bad-anchor", "D2 no-index-row"}
    assert cd.compare({"D1 bad-anchor", "D2 no-index-row"}, base) == []
    errors = cd.compare({"D1 bad-anchor", "D3 duplicate-heading"}, base)
    assert any("new violation: D3 duplicate-heading" in e for e in errors)
    assert any("stale baseline entry: D2 no-index-row" in e for e in errors)


def test_repo_decisions_match_baseline():
    found = cd.check(cd.DECISIONS.read_text(encoding="utf-8"))
    baseline = cd.parse_baseline(cd.BASELINE.read_text(encoding="utf-8"))
    assert cd.compare(found, baseline) == []


def test_added_numbers_and_collisions():
    diff = "+++ b/docs/DECISIONS.md\n+### D420. x\n ### D5. old\n+### D421a: y\n+text ### D9\n"
    assert cd.added_numbers(diff) == {"420", "421a"}
    out = cd.find_collisions({"5"}, {1: {"420", "5"}, 2: {"420", "7"}, 3: {"8"}})
    assert out == [
        "D5: already on main and added by PR 1",
        "D420: claimed by PRs 1, 2",
    ]


def test_against_open_prs_skips_without_gh(monkeypatch, capsys):
    monkeypatch.setattr(cd.shutil, "which", lambda _name: None)
    assert cd.against_open_prs() == 0
    assert "skipped" in capsys.readouterr().out
