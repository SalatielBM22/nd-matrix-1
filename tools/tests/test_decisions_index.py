from __future__ import annotations

import decisions_index as di

ENTRIES = {
    "D022-a.md": "### D22. Old `a|b`\n\n- **Status:** accepted 2026-11-13\n",
    "D1074-b.md": "### D1074. New\n\n- **Status:** proposed\n- **Decided by:** x, 2026-12-22\n",
    "notes.md": "ignored",
}


def test_build_orders_by_number_and_escapes_pipes():
    assert di.build(ENTRIES).splitlines()[2:] == [
        "| [D1074](decisions/D1074-b.md) | 2026-12-22 | New | proposed |",
        "| [D22](decisions/D022-a.md) | 2026-11-13 | Old `a\\|b` | accepted |",
    ]


def test_build_filters_by_word():
    assert len(di.build(ENTRIES, "OLD").splitlines()) == 3


def test_main_prints_every_decision_of_the_repo(capsys):
    assert di.main(["x"]) == 0
    assert "[D1](decisions/D001-" in capsys.readouterr().out
