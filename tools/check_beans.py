#!/usr/bin/env python3
"""Check that every `.beans/**/*.md` has valid YAML front matter.

The `beans` CLI fails to load a bean whose front matter is invalid YAML.

Usage: python tools/check_beans.py

The front matter of a bean is a flat block between two `---` lines: `key: value` lines, `- item`
list lines under a key, and `#` comments. The check needs no YAML library (CI installs only
the dev group) and covers the subset the CLI writes:

* the file starts with `---` and has a closing `---`;
* every line is blank, a comment, a `- item` or `key: value`; keys are unique;
* a plain (unquoted) scalar must not start with a YAML indicator character or contain `: `
  (the bug that broke `ns4-b3pg`: `title: B3 presence gaps: reconcile ...`): quote it;
* `|` / `>` block scalars and `[..]` / `{..}` flow values are accepted;
* a quoted scalar must close its quote and have nothing after it but a comment.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BEANS = ROOT / ".beans"

KEY_RE = re.compile(r"^([A-Za-z_][A-Za-z0-9_-]*):(?:\s+(.*))?$")
INDICATORS = "]}&*!%@`,?"


def check_scalar(value: str) -> str | None:
    """Error text for an invalid scalar, or None."""
    if not value:
        return None
    if value[0] in "\"'":
        quote = value[0]
        i = 1
        while i < len(value):
            if quote == '"' and value[i] == "\\":
                i += 2
                continue
            if value[i] == quote:
                if quote == "'" and value[i + 1 : i + 2] == "'":
                    i += 2
                    continue
                break
            i += 1
        else:
            return f"unclosed {quote} quote"
        rest = value[i + 1 :].strip()
        if rest and not rest.startswith("#"):
            return f"text after closing quote: {rest[:30]!r}"
        return None
    if value[0] in "[{":
        close = "]" if value[0] == "[" else "}"
        return None if value.rstrip().endswith(close) else f"unclosed {value[0]!r} flow value"
    if value[0] in INDICATORS or (value[0] in "-:#" and value[1:2] != " " and value[0] != "-"):
        return f"plain scalar starts with {value[0]!r}; quote it"
    plain = value.split(" #", 1)[0]
    if ": " in plain or plain.endswith(":"):
        return "plain scalar contains ': '; quote it"
    return None


def check_front_matter(text: str) -> list[str]:
    """Pure check of one file's text. Returns error strings (empty = valid)."""
    lines = text.splitlines()
    if not lines or lines[0].rstrip() != "---":
        return ["line 1: front matter must start with '---'"]
    errors: list[str] = []
    keys: set[str] = set()
    block = False  # inside a `|` or `>` block scalar: indented lines are free text
    for n, raw in enumerate(lines[1:], start=2):
        if raw.rstrip() == "---":
            return errors
        line = raw.rstrip()
        if block and (not line.strip() or line[0] in " \t"):
            continue
        block = False
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if line.lstrip().startswith("- ") or line.strip() == "-":
            err = check_scalar(line.lstrip()[2:].strip())
            if err:
                errors.append(f"line {n}: list item: {err}")
            continue
        m = KEY_RE.match(line)
        if not m:
            errors.append(f"line {n}: not 'key: value': {line[:40]!r}")
            continue
        key = m.group(1)
        if key in keys:
            errors.append(f"line {n}: duplicate key {key!r}")
        keys.add(key)
        value = (m.group(2) or "").strip()
        if re.match(r"^[|>][+-]?\d?(\s+#.*)?$", value):
            block = True
            continue
        err = check_scalar(value)
        if err:
            errors.append(f"line {n}: {key}: {err}")
    return [*errors, "front matter is not closed with '---'"]


def bean_files(root: Path = BEANS) -> list[Path]:
    return sorted(root.rglob("*.md"))


def main() -> int:
    bad = 0
    files = bean_files()
    for path in files:
        for err in check_front_matter(path.read_text(encoding="utf-8")):
            print(f"{path.relative_to(ROOT)}: {err}")
            bad += 1
    if bad:
        return 1
    print(f"check_beans: ok ({len(files)} files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
