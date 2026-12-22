#!/usr/bin/env python3
"""Ratchet: the decision log (`docs/decisions/`, one file per decision) stays well formed.

Usage:
    python tools/check_decisions.py                                   # the whole log
    python tools/check_decisions.py --pr N --base REF [--head REF]    # names of added files (CI)

A new decision takes its pull request number as its `D<n>` (a second one in the same PR adds a
letter, `D<n>a`), so parallel PRs never claim the same number or edit the same file. Violations,
one key per line:

| key | meaning |
|---|---|
| `<file> bad-filename` | not `D<3+ digits>[letter]-<slug>.md` |
| `D<n> duplicate-number` | two files carry the same number |
| `D<n> heading-mismatch` | the file is not exactly one `### D<n>.` heading, on line 1 |
| `D<n> missing-<field>` | a required bullet is absent (see `FIELDS`) |
| `<path> broken-link:<url>` | a link from a decision, or to one, has no target file |
| `<path> old-link` | a link to an anchor of the former single-file log |
| `docs/DECISIONS.md has-entry` | a decision or index row was added to the static page |

`Decided by` is only required once the status is not `proposed` (rule: "Decided by once decided").

Legacy violations are listed in `tools/decisions-baseline.txt` (one key per line, `#` comments).
Like `tools/test-baseline.txt` and `tools/fw-derived-baseline.txt` it may only shrink: the check
fails on a violation that is not in the baseline (new) and on a baseline line that no longer
matches a violation (stale: delete it). `python tools/decisions_index.py` prints the index.

With `--pr`, only the files that the pull request adds under `docs/decisions/` are checked: each
must be `D<PR>` or `D<PR><letter>` (`<file> not-pr-number`). A number that the base still holds in
the single-file `docs/DECISIONS.md` is exempt: it was moved, not added.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DECISIONS_DIR = ROOT / "docs" / "decisions"
BASELINE = ROOT / "tools" / "decisions-baseline.txt"

FIELDS = ("Status", "Decided by", "Context", "Decision", "Why", "Alternatives", "Impact")
NAME_RE = re.compile(r"^D(\d{3,}[a-z]?)-[a-z0-9\w-]+\.md$")
HEADING_RE = re.compile(r"^### D(\d+[a-z]?)(?=[.:\s]|$)[.:]?\s*(.*)$")
FIELD_RE = re.compile(r"^[-*]\s+\*\*([^*]+?)\*\*")
FENCE_RE = re.compile(r"^\s*(```|~~~)")
CODE_SPAN_RE = re.compile(r"`[^`]*`")
LINK_RE = re.compile(r"\]\(([^)\s]+)\)")
OLD_LINK_RE = re.compile(r"DECISIONS\.md#d\d")
ENTRY_IN_PAGE_RE = re.compile(r"^(### D\d|\|\s*\[D\d)", re.MULTILINE)


def number_key(number: str) -> str:
    """`022` and `22` are the same decision: `22`; letter suffixes are kept."""
    return number.lstrip("0") or "0"


def unfenced(text: str) -> list[str]:
    """The lines of `text` outside code fences."""
    out: list[str] = []
    fenced = False
    for line in text.splitlines():
        if FENCE_RE.match(line):
            fenced = not fenced
        elif not fenced:
            out.append(line)
    return out


def fields(text: str) -> dict[str, str]:
    """Field name (without colon) to its first line, from `- **Name:** ...` bullets."""
    out: dict[str, str] = {}
    for line in unfenced(text):
        m = FIELD_RE.match(line)
        if m:
            name = m.group(1).strip().rstrip(":").strip()
            out.setdefault(name, line[m.end() :].lstrip(": ").strip())
    return out


def check_entries(entries: dict[str, str]) -> set[str]:
    """Pure check of `{file name: text}`. Returns violation keys (empty set = clean)."""
    found: set[str] = set()
    seen: set[str] = set()
    for name, text in sorted(entries.items()):
        m = NAME_RE.match(name)
        if not m:
            found.add(f"{name} bad-filename")
            continue
        number = number_key(m.group(1))
        if number in seen:
            found.add(f"D{number} duplicate-number")
        seen.add(number)
        headings = [h for h in map(HEADING_RE.match, unfenced(text)) if h]
        first = HEADING_RE.match(text.split("\n", 1)[0])
        if len(headings) != 1 or not first or first.group(1) != number:
            found.add(f"D{number} heading-mismatch")
        present = fields(text)
        decided = not present.get("Status", "").lower().startswith("proposed")
        for field in FIELDS:
            if field not in present and (field != "Decided by" or decided):
                found.add(f"D{number} missing-{field.lower().replace(' ', '-')}")
    return found


def check_links(path: str, text: str, root: Path) -> set[str]:
    """Violations of the links in the tracked file `path` (relative to `root`)."""
    found: set[str] = set()
    if OLD_LINK_RE.search(text) and not path.startswith("tools/"):
        found.add(f"{path} old-link")
    if not path.endswith(".md"):
        return found
    inside = path.startswith("docs/decisions/")
    for line in unfenced(text):
        for url in LINK_RE.findall(CODE_SPAN_RE.sub("", line)):
            target = url.partition("#")[0]
            if not target or re.match(r"[a-z]+:", target):
                continue
            if not (inside or re.search(r"(^|/)decisions/|(^|/)D\d{3,}[a-z]?-", target)):
                continue
            if not (root / path).parent.joinpath(target).exists():
                found.add(f"{path} broken-link:{url}")
    return found


def read_entries(directory: Path = DECISIONS_DIR) -> dict[str, str]:
    return {p.name: p.read_text(encoding="utf-8") for p in sorted(directory.glob("*.md"))}


def repo_files(root: Path = ROOT) -> list[str]:
    """Tracked and new (not ignored) text files that may link to a decision."""
    out = subprocess.run(
        ["git", "ls-files", "-z", "-co", "--exclude-standard", "*.md", "*.rs", "*.py", "*.txt"],
        check=True,
        capture_output=True,
        text=True,
        cwd=root,
    ).stdout
    return [p for p in out.split("\0") if p and (root / p).is_file()]


def check_repo(root: Path = ROOT) -> set[str]:
    found = check_entries(read_entries(root / "docs" / "decisions"))
    page = (root / "docs" / "DECISIONS.md").read_text(encoding="utf-8")
    if ENTRY_IN_PAGE_RE.search(page):
        found.add("docs/DECISIONS.md has-entry")
    for path in repo_files(root):
        text = (root / path).read_text(encoding="utf-8", errors="replace")
        found |= check_links(path, text, root)
    return found


def misnamed(added: list[str], pr: int, moved: set[str]) -> set[str]:
    """Violations among the decision file names `added` by pull request `pr`."""
    found: set[str] = set()
    for name in added:
        m = NAME_RE.match(name)
        if not m:
            found.add(f"{name} bad-filename")
            continue
        number = number_key(m.group(1))
        if number not in moved and number.rstrip("abcdefghijklmnopqrstuvwxyz") != str(pr):
            found.add(f"{name} not-pr-number")
    return found


def _git(root: Path, *args: str) -> str:
    return subprocess.run(
        ["git", *args], check=True, capture_output=True, text=True, encoding="utf-8", cwd=root
    ).stdout


def check_pr(pr: int, base: str, head: str = "HEAD", root: Path = ROOT) -> set[str]:
    """`misnamed` for the files that `head` adds since its merge base with `base`."""
    diff = _git(
        root,
        "diff",
        "--name-only",
        "--find-renames",
        "--diff-filter=A",
        f"{base}...{head}",
        "--",
        "docs/decisions/*.md",
    )
    page = _git(root, "show", f"{base}:docs/DECISIONS.md")
    moved = {number_key(m.group(1)) for m in map(HEADING_RE.match, unfenced(page)) if m is not None}
    return misnamed([Path(line).name for line in diff.splitlines()], pr, moved)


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
        f"new violation: {key} (fix it; never add it to the baseline)"
        for key in sorted(found - baseline)
    ]
    errors += [
        f"stale baseline entry: {key} no longer occurs; remove it from "
        "tools/decisions-baseline.txt (the ratchet only goes down)"
        for key in sorted(baseline - found)
    ]
    return errors


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--pr", type=int, help="pull request number; checks added file names")
    ap.add_argument("--base", help="base commit of the pull request (with --pr)")
    ap.add_argument("--head", default="HEAD", help="head commit of the pull request")
    args = ap.parse_args(argv)
    if args.pr is not None:
        if not args.base:
            ap.error("--pr needs --base")
        errors = sorted(check_pr(args.pr, args.base, args.head))
        for key in errors:
            print(f"new violation: {key} (name it docs/decisions/D{args.pr}-slug.md)")
        if not errors:
            print(f"check_decisions: ok (files added by PR {args.pr} carry its number)")
        return 1 if errors else 0
    found = check_repo()
    errors = compare(found, parse_baseline(BASELINE.read_text(encoding="utf-8")))
    for e in errors:
        print(e)
    if errors:
        return 1
    print(f"check_decisions: ok ({len(found)} legacy violations in the baseline)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
