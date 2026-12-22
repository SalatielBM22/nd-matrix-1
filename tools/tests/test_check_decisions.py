from __future__ import annotations

import subprocess

import check_decisions as cd


def body(num: str, omit: str = "", status: str = "accepted") -> str:
    values = {
        "Status": status,
        "Decided by": "owner",
        "Context": "c",
        "Decision": "d",
        "Why": "w",
        "Alternatives": "a",
        "Impact": "i",
    }
    lines = [f"- **{k}:** {v}" for k, v in values.items() if k != omit]
    return f"### D{num}. Title\n\n" + "\n".join(lines) + "\n"


def test_clean_entries_pass():
    entries = {"D022-a.md": body("22"), "D1074-b.md": body("1074"), "D1074a-c.md": body("1074a")}
    assert cd.check_entries(entries) == set()


def test_proposed_needs_no_decided_by():
    text = body("1", omit="Decided by", status="proposed")
    assert cd.check_entries({"D001-a.md": text}) == set()


def test_duplicate_number_and_bad_filename():
    entries = {"D314-a.md": body("314"), "D314-b.md": body("314"), "notes.md": "x"}
    assert cd.check_entries(entries) == {"D314 duplicate-number", "notes.md bad-filename"}


def test_heading_mismatch():
    for text in (body("2"), "intro\n" + body("1"), body("1") + body("3")):
        assert "D1 heading-mismatch" in cd.check_entries({"D001-a.md": text}), text


def test_fenced_heading_and_fields_are_ignored():
    text = body("1") + "```\n### D55. fake\n```\n"
    assert cd.check_entries({"D001-a.md": text}) == set()


def test_missing_fields():
    for field in cd.FIELDS:
        found = cd.check_entries({"D001-a.md": body("1", omit=field)})
        assert f"D1 missing-{field.lower().replace(' ', '-')}" in found, field


def test_links(tmp_path):
    (tmp_path / "docs" / "decisions").mkdir(parents=True)
    (tmp_path / "docs" / "decisions" / "D001-a.md").write_text("x", encoding="utf-8")
    good = "[D1](decisions/D001-a.md#x) `[no](decisions/gone.md)` [o](other.md)"
    assert cd.check_links("docs/a.md", good, tmp_path) == set()
    assert cd.check_links("docs/a.md", "[D2](decisions/D002-b.md)", tmp_path) == {
        "docs/a.md broken-link:decisions/D002-b.md"
    }
    assert cd.check_links("docs/decisions/D001-a.md", "[r](../gone.md)", tmp_path) == {
        "docs/decisions/D001-a.md broken-link:../gone.md"
    }
    old = "see DECISIONS.md" + "#d22-title"
    assert cd.check_links("crates/x.rs", old, tmp_path) == {"crates/x.rs old-link"}


def test_static_page_rejects_entries():
    assert cd.ENTRY_IN_PAGE_RE.search("# t\n\n### D5. x\n")
    assert cd.ENTRY_IN_PAGE_RE.search("| [D5](#d5) | x |\n")
    assert not cd.ENTRY_IN_PAGE_RE.search(cd.ROOT.joinpath("docs/DECISIONS.md").read_text("utf-8"))


def test_misnamed_additions():
    added = ["D1076-a.md", "D1076b-b.md", "D022-moved.md", "D503-c.md", "D10760-d.md", "x.md"]
    assert cd.misnamed(added, 1076, {"22"}) == {
        "D503-c.md not-pr-number",
        "D10760-d.md not-pr-number",
        "x.md bad-filename",
    }


def test_check_pr_reads_only_what_the_branch_adds(tmp_path):
    def git(*args):
        base = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid"]
        subprocess.run([*base, *args], check=True, capture_output=True, cwd=tmp_path)

    def commit(path, text):
        (tmp_path / path).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / path).write_text(text, encoding="utf-8")
        git("add", "-A")
        git("commit", "-qm", path)

    git("init", "-q", "-b", "main")
    commit("docs/DECISIONS.md", "### D22. Old\n")
    git("checkout", "-qb", "pr")
    commit("docs/decisions/D022-old.md", body("22"))
    commit("docs/decisions/D007-wrong.md", body("7"))
    commit("docs/decisions/D009-mine.md", body("9"))
    git("checkout", "-q", "main")
    commit("docs/decisions/D008-other-pr.md", body("8"))
    git("checkout", "-q", "pr")
    git("merge", "-q", "--no-edit", "main")
    assert cd.check_pr(9, "main", root=tmp_path) == {"D007-wrong.md not-pr-number"}


def test_baseline_parse_and_compare():
    base = cd.parse_baseline("# c\n\nD1  missing-why\nD2 duplicate-number\n")
    assert base == {"D1 missing-why", "D2 duplicate-number"}
    assert cd.compare(set(base), base) == []
    errors = cd.compare({"D1 missing-why", "D3 duplicate-number"}, base)
    assert any("new violation: D3 duplicate-number" in e for e in errors)
    assert any("stale baseline entry: D2 duplicate-number" in e for e in errors)


def test_repo_decisions_match_baseline():
    baseline = cd.parse_baseline(cd.BASELINE.read_text(encoding="utf-8"))
    assert cd.compare(cd.check_repo(), baseline) == []
