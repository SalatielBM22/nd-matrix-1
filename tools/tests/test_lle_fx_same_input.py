import json
import struct

import lle_fx_same_input as si
import numpy as np

RATE = 43402


def write(path, amp):
    """A stereo float WAV of a 440 Hz tone that stops at 0.4 s."""
    path.parent.mkdir(parents=True, exist_ok=True)
    t = np.arange(int(RATE * 0.6)) / RATE
    x = (amp * np.sin(2 * np.pi * 440 * t) * (t < 0.4)).astype("<f4")
    data = np.stack([x, x], axis=1).tobytes()
    fmt = struct.pack("<HHIIHH", 3, 2, RATE, RATE * 8, 8, 32)
    head = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt "
    path.write_bytes(
        head + struct.pack("<I", 16) + fmt + b"data" + struct.pack("<I", len(data)) + data
    )


def test_a_louder_native_chain_is_reported_and_ranked(tmp_path):
    work, out = tmp_path / "w", tmp_path / "o"
    rows = []
    for slug, native in (("same", 0.1), ("loud", 0.4)):
        for variant in ("wet", "dry"):
            write(si.fc.paths(work, slug, variant)[0], 0.1)
        write(out / f"{slug}.wav", native)
        rows.append({"slug": slug, "engines": ["synth"], "fx": "syn1:rvb"})
    rows.append({"slug": "bad", "error": "silent"})
    (out / "index.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))

    got = si.measure(work, out)

    assert [r["slug"] for r in got] == ["loud", "same"]
    assert got[0]["cause"] == "level"
    assert abs(float(got[0]["gap_level"]) - 12.0) < 0.2
    assert abs(float(got[0]["native_level"]) - 12.0) < 0.2
    assert float(got[0]["oracle_level"]) == 0.0
    assert got[1]["cause"] == ""
    lines = si.summary(got)
    assert lines[2].startswith("| all | 2 | 1 |")
    assert lines[3].startswith("| synth | 2 |")


def test_main_writes_the_csv_without_running_the_binary(tmp_path):
    work, out = tmp_path / "w", tmp_path / "o"
    out.mkdir(parents=True)
    (out / "index.jsonl").write_text("")
    csv = tmp_path / "x.csv"
    assert si.main(["--work", str(work), "--out-dir", str(out), "--csv", str(csv)]) == 0
    assert csv.read_text().startswith("slug,engines,fx,score,cause,gap_level")


def test_split_writes_the_variants_and_renders_only_the_missing_ones(tmp_path, monkeypatch):
    calls, runs = [], []
    (tmp_path / "index.jsonl").write_text('{"slug": "a.amp"}\n{"slug": "a.rvb"}\n')
    monkeypatch.setattr(si.subprocess, "run", lambda cmd, check: calls.append(cmd))
    monkeypatch.setattr(si.fc, "done", lambda work, slug, v: slug == "a.amp")
    monkeypatch.setattr(si.fc, "run_oracle", lambda *args: runs.append(args[3]["slug"]))
    ns = si.argparse.Namespace(
        exe="bin", work="w", split_dir=tmp_path, split="a", lle_dir="l", oracle_exe="o", jobs=2
    )

    si.split(ns)

    assert calls[0][-2:] == ["--split", "a"]
    assert runs == ["a.rvb"]
