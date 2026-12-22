from __future__ import annotations

import check_beans as cb

OK = (
    "---\n# ns4-x\ntitle: Plain title\nstatus: todo\nblocked_by:\n"
    "    - ns4-a\n---\n\nbody: not yaml\n"
)


def test_valid_front_matter():
    assert cb.check_front_matter(OK) == []


def test_unquoted_colon_title_is_rejected_and_quoted_accepted():
    bad = "---\ntitle: B3 presence gaps: reconcile\n---\n"
    assert any("title" in e for e in cb.check_front_matter(bad))
    assert cb.check_front_matter('---\ntitle: "B3 gaps: reconcile"\n---\n') == []


def test_structure_errors():
    assert cb.check_front_matter("no front matter\n")
    assert cb.check_front_matter("---\ntitle: x\n")  # not closed
    assert cb.check_front_matter("---\ntitle: x\ntitle: y\n---\n")  # duplicate key
    assert cb.check_front_matter("---\njunk line\n---\n")
    assert cb.check_front_matter('---\ntitle: "open\n---\n')
    assert cb.check_front_matter('---\ntitle: "a" b\n---\n')


def test_block_and_flow_values_accepted():
    text = "---\ntitle: |\n    a: b\n    c\nlabels: [a, b]\n---\n"
    assert cb.check_front_matter(text) == []
    assert cb.check_front_matter("---\nlabels: [a, b\n---\n")


def test_every_bean_in_repo_is_valid():
    for path in cb.bean_files():
        assert cb.check_front_matter(path.read_text(encoding="utf-8")) == [], path
