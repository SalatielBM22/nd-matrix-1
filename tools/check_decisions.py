#!/usr/bin/env python3
"""Ratchet: `docs/DECISIONS.md` stays well formed (hygiene of the decision log).

Usage:
    python tools/check_decisions.py                      # CI check, offline
    python tools/check_decisions.py --against-open-prs   # local only, needs `gh`

The default check parses `docs/DECISIONS.md` and reports these violations, each keyed
`D<n> <kind>` (`<n>` may carry a letter, as in `D97a`):

| kind | meaning |
|---|---|
| `duplicate-heading` | two `### D<n>` headings share a number |
| `no-index-row` | a heading has no row in the `## Index` table |
| `no-heading` | an index row has no heading |
| `duplicate-index-row` | two index rows share a number |
| `bad-anchor` | the row anchor is not the GitHub slug of the heading |
| `missing-<field>` | a required bullet is absent (see `FIELDS`) |

`Decided by` is only required once the status is not `proposed` (rule: "Decided by once decided").

Legacy violations are listed in `tools/decisions-baseline.txt` (one key per line, `#` comments).
Like `tools/test-baseline.txt` and `tools/fw-derived-baseline.txt` it may only shrink: the check
fails on a violation that is not in the baseline (new) and on a baseline line that no longer
matches a violation (stale: delete it).

`--against-open-prs` lists decision numbers claimed by two open pull requests, or by an open pull
request and `origin/main`. It is skipped with a message when `gh` is absent and never runs in CI.
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DECISIONS = ROOT / "docs" / "DECISIONS.md"
BASELINE = ROOT / "tools" / "decisions-baseline.txt"

FIELDS = ("Status", "Decided by", "Context", "Decision", "Why", "Alternatives", "Impact")
HEADING_RE = re.compile(r"^### D(\d+[a-z]?)(?=[.:\s]|$)(.*)$")
INDEX_RE = re.compile(r"^\|\s*\[D(\d+[a-z]?)\]\(#([^)]*)\)")
FIELD_RE = re.compile(r"^[-*]\s+\*\*([^*]+?)\*\*")
FENCE_RE = re.compile(r"^\s*(```|~~~)")


def github_slug(text: str) -> str:
    """GitHub heading anchor: lowercase, drop punctuation, spaces become hyphens."""
    text = text.strip().lower()
    text = re.sub(r"[^\w\- ]", "", text)
    return text.replace(" ", "-")


class Heading:
    def __init__(self, number: str, text: str, body: list[str]) -> None:
        self.number = number
        self.text = text
        self.body = body

    def fields(self) -> dict[str, str]:
        """Field name (without colon) to its first line, from `- **Name:** ...` bullets."""
        out: dict[str, str] = {}
        for line in self.body:
            m = FIELD_RE.match(line)
            if m:
                name = m.group(1).strip().rstrip(":").strip()
                out.setdefault(name, line[m.end() :].lstrip(": ").strip())
        return out


def parse(text: str) -> tuple[list[Heading], list[tuple[str, str]]]:
    """Return the decision headings and the index rows `(number, anchor)`, in file order."""
    headings: list[Heading] = []
    rows: list[tuple[str, str]] = []
    fenced = False
    for line in text.splitlines():
        if FENCE_RE.match(line):
            fenced = not fenced
        if fenced:
            if headings:
                headings[-1].body.append(line)
            continue
        h = HEADING_RE.match(line)
        if h:
            headings.append(Heading(h.group(1), line[4:].strip(), []))
            continue
        if headings:
            headings[-1].body.append(line)
            continue
        r = INDEX_RE.match(line)
        if r:
            rows.append((r.group(1), r.group(2)))
    return headings, rows


def check(text: str) -> set[str]:
    """Pure check. Returns violation keys (empty set = clean)."""
    headings, rows = parse(text)
    found: set[str] = set()
    first: dict[str, Heading] = {}
    slugs: dict[str, str] = {}
    seen_slug: dict[str, int] = {}
    for h in headings:
        base = github_slug(h.text)
        n = seen_slug.get(base, 0)
        seen_slug[base] = n + 1
        slugs.setdefault(h.number, base if n == 0 else f"{base}-{n}")
        if h.number in first:
            found.add(f"D{h.number} duplicate-heading")
        else:
            first[h.number] = h
    seen_rows: set[str] = set()
    for number, anchor in rows:
        if number in seen_rows:
            found.add(f"D{number} duplicate-index-row")
            continue
        seen_rows.add(number)
        if number not in first:
            found.add(f"D{number} no-heading")
        elif anchor != slugs[number]:
            found.add(f"D{number} bad-anchor")
    for number, h in first.items():
        if number not in seen_rows:
            found.add(f"D{number} no-index-row")
        fields = h.fields()
        decided = not fields.get("Status", "").lower().startswith("proposed")
        for name in FIELDS:
            if name not in fields and (name != "Decided by" or decided):
                found.add(f"D{number} missing-{name.lower().replace(' ', '-')}")
    return found


def parse_baseline(text: str) -> set[str]:
    out: set[str] = set()
    for raw in text.splitlines():
        line = raw.strip()
        if line and not line.startswith("#"):
            out.add(" ".join(line.split()))
    return out


def compare(found: set[str], baseline: set[str]) -> list[str]:
    """Error strings for new violations and stale baseline lines."""
    errors = [
        f"new violation: {key} (fix docs/DECISIONS.md; never add it to the baseline)"
        for key in sorted(found - baseline)
    ]
    errors += [
        f"stale baseline entry: {key} no longer occurs; remove it from "
        "tools/decisions-baseline.txt (the ratchet only goes down)"
        for key in sorted(baseline - found)
    ]
    return errors


def find_collisions(main: set[str], claims: dict[int, set[str]]) -> list[str]:
    """Numbers claimed by two open PRs (`claims`: PR number to numbers) or by a PR and main."""
    owners: dict[str, list[int]] = {}
    for pr, numbers in claims.items():
        for n in numbers:
            owners.setdefault(n, []).append(pr)
    out: list[str] = []
    for n in sorted(owners, key=lambda s: (int(re.sub(r"\D", "", s)), s)):
        prs = sorted(owners[n])
        if n in main:
            out.append(f"D{n}: already on main and added by PR {', '.join(map(str, prs))}")
        elif len(prs) > 1:
            out.append(f"D{n}: claimed by PRs {', '.join(map(str, prs))}")
    return out


def added_numbers(diff: str) -> set[str]:
    """Decision numbers whose `### D<n>` heading a unified diff adds."""
    out: set[str] = set()
    for line in diff.splitlines():
        m = re.match(r"^\+### D(\d+[a-z]?)(?=[.:\s]|$)", line)
        if m:
            out.add(m.group(1))
    return out


def _gh(*args: str) -> str:
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def open_pr_numbers() -> list[int]:
    """Open PR numbers via the REST API (`gh pr list` needs GraphQL, which some sandboxes block)."""
    out: list[int] = []
    for page in range(1, 20):
        url = f"repos/{{owner}}/{{repo}}/pulls?state=open&per_page=100&page={page}"
        numbers = [int(n) for n in re.findall(r'"number":(\d+),"state"', _gh("api", url))]
        out += numbers
        if len(numbers) < 100:
            break
    return out


def pr_diff(number: int) -> str:
    """Unified diff of a PR (same text as `gh pr diff <n>`)."""
    url = f"repos/{{owner}}/{{repo}}/pulls/{number}"
    return _gh("api", "-H", "Accept: application/vnd.github.diff", url)


def against_open_prs() -> int:
    if shutil.which("gh") is None:
        print("check_decisions: --against-open-prs skipped: `gh` is not installed")
        return 0
    try:
        main_text = subprocess.run(
            ["git", "show", "origin/main:docs/DECISIONS.md"],
            check=True,
            capture_output=True,
            text=True,
            cwd=ROOT,
        ).stdout
    except subprocess.CalledProcessError:
        print("check_decisions: origin/main not fetched; using the working tree copy")
        main_text = DECISIONS.read_text(encoding="utf-8")
    main = {h.number for h in parse(main_text)[0]}
    try:
        prs = open_pr_numbers()
        claims = {pr: added_numbers(pr_diff(pr)) for pr in prs}
    except subprocess.CalledProcessError as exc:
        print(f"check_decisions: gh failed, skipped: {exc.stderr.strip()[:200]}")
        return 0
    claims = {pr: nums for pr, nums in claims.items() if nums}
    problems = find_collisions(main, claims)
    for p in problems:
        print(f"collision: {p}")
    print(f"check_decisions: {len(prs)} open PRs, {len(problems)} collisions")
    return 1 if problems else 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--against-open-prs", action="store_true", help="local only, needs gh")
    args = ap.parse_args(argv[1:])
    if args.against_open_prs:
        return against_open_prs()
    found = check(DECISIONS.read_text(encoding="utf-8"))
    baseline = parse_baseline(BASELINE.read_text(encoding="utf-8"))
    errors = compare(found, baseline)
    for e in errors:
        print(e)
    if errors:
        return 1
    print(f"check_decisions: ok ({len(found)} legacy violations in the baseline)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
