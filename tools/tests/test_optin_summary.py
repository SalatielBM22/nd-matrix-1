import json

import optin_summary as o

BASE = {"rms": 0.1, "peak": 0.5, "clipped": 0, "silent": False, "nan": 0, "inf": 0}


def row(entry, changed, digest="a"):
    return {"entry": entry, "hash": digest, "base": BASE, "changed": changed}


def test_stats_and_table(tmp_path, capsys):
    louder = {**BASE, "rms": 0.2, "clipped": 3, "residual_db": -6.0}
    rows = tmp_path / "r.jsonl"
    rows.write_text(json.dumps(row("p", {"x": louder})) + "\n" + json.dumps(row("q", {})) + "\n")
    variants = tmp_path / "v.txt"
    variants.write_text("base: --a\nx: --x\ny: --y\n")
    assert o.main([str(rows), "--variants", str(variants)]) == 0
    out = capsys.readouterr().out
    assert "| `x` | 1 | 6.02 / 6.02 / 6.02 | 1 / 1 |" in out
    assert "1 / 0 / 0 |" in out
    assert "| `y` | 0 |" in out


def test_compare_counts_only_changed_hashes():
    before = {"p": row("p", {}), "q": row("q", {})}
    after = {"p": row("p", {}, "b"), "q": row("q", {})}
    result = o.compare(before, after)
    assert result["programs"] == 2
    assert result["entries"] == ["p"]


def test_silent_and_panic_are_flagged():
    s = o.stats([("p", BASE, {**BASE, "rms": 0.0, "silent": True}), ("q", BASE, {"panic": "x"})])
    assert s["new_silent"] == ["p"]
    assert s["bad"] == ["q"]
