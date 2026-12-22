#!/usr/bin/env python3
"""Print the decision index, built from `docs/decisions/` (nothing is committed).

Usage:
    python tools/decisions_index.py            # all decisions, newest number first
    python tools/decisions_index.py reverb     # rows that contain the word (any case)

The output is a Markdown table with links relative to `docs/`.
"""

from __future__ import annotations

import re
import sys

from check_decisions import HEADING_RE, NAME_RE, fields, read_entries

DATE_RE = re.compile(r"\d{4}-\d{2}-\d{2}")


def row(name: str, text: str) -> tuple[tuple[int, str, str], str]:
    """Sort key and table row of one decision file."""
    number = NAME_RE.match(name).group(1).lstrip("0")
    heading = HEADING_RE.match(text.split("\n", 1)[0])
    title = heading.group(2) if heading else name
    present = fields(text)
    status = present.get("Status", "")
    date = DATE_RE.search(f"{status} {present.get('Decided by', '')}")
    word = re.match(r"[A-Za-z]*", status).group(0).lower()
    key = (int(re.sub(r"\D", "", number)), number, name)
    title = title.replace("|", "\\|")
    cells = f"[D{number}](decisions/{name}) | {date.group(0) if date else ''} | {title} | {word}"
    return key, f"| {cells} |"


def build(entries: dict[str, str], term: str = "") -> str:
    rows = sorted((row(n, t) for n, t in entries.items() if NAME_RE.match(n)), reverse=True)
    lines = [line for _, line in rows if term.lower() in line.lower()]
    return "\n".join(["| # | Date | Decision | Status |", "|---|---|---|---|", *lines])


def main(argv: list[str]) -> int:
    print(build(read_entries(), " ".join(argv[1:])))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
