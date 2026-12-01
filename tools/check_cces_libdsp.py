#!/usr/bin/env python3
"""Builds the CCES libdsp from its sources and searches the DSP images for its routines.

    python tools/check_cces_libdsp.py build LIB CHIP OPT OUTDIR [--cces DIR]
    python tools/check_cces_libdsp.py search OBJDIR IMAGE... [--control OBJECT]

`build` (LIB is `libdsp`, `libc` or `libcc`; CHIP for example `489` or `sc573`; OPT `O` or `Os`:
the vendor release uses `Os` for the 214xx and `O` for the 2156x/2157x families) copies
`SHARC/lib/src/{libdsp_src,libc_src,libcc_src,common.mk}` of the local CCES install into a
temporary tree (the headers are linked, not copied), runs the install's `make` with the library's
own `Makefile` (so every `-D` macro and char-size flavour of the vendor build is used: the ten
files that do not assemble standalone build) and collects the `*.doj` objects in OUTDIR.
Vendor files never enter the repository (D20, D128).

`search` cuts the executable sections of every object into 8-byte windows at every parcel offset
(windows with fewer than 3 distinct bytes dropped) and looks each window up in the windows of the
flat SRAM images (`tools/ns4_dsp_ldr.py --sram`, `tools/ns4_dsp_raw.py --sram`). A control with
every window xor-ed by 0x5A gives the chance rate; `--control OBJECT` (an object built from a
kernel that is known to be in the firmware) must hit. Per object only names, window counts, hit
counts and the longest run of consecutive hits are printed: no firmware bytes or disassembly.
"""

import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
LIB_DIRS = ("libdsp_src", "libc_src", "libcc_src")
LIBS = {"libdsp": "libdsp_src", "libc": "libc_src", "libcc": "libcc_src"}
WIDTH = 8
PAGE = 4096


def elf_exec_sections(blob: bytes) -> list[bytes]:
    """Bytes of the `SHF_EXECINSTR` sections of a 32-bit little-endian ELF object (the same
    helper is in `check_cces_boot.py`, which lives in another change)."""
    shoff = struct.unpack_from("<I", blob, 0x20)[0]
    shnum = struct.unpack_from("<H", blob, 0x30)[0]
    out = []
    for i in range(shnum):
        _n, typ, flags, _a, off, size = struct.unpack_from("<6I", blob, shoff + i * 40)
        if typ == 1 and flags & 4 and size:
            out.append(blob[off : off + size])
    return out


def windows(section: bytes, width: int = WIDTH, step: int = 2) -> set[bytes]:
    """Windows at every parcel offset with at least 3 distinct bytes."""
    return {
        section[i : i + width]
        for i in range(0, len(section) - width + 1, step)
        if len(set(section[i : i + width])) >= 3
    }


def to_image_order(section: bytes, isa: bool = False) -> bytes:
    """Object-file code bytes in the byte order of the flat SRAM images: the object stores
    parcels big-endian, the flat image little-endian (VISA code). ISA code (`-nwc`, 48-bit words)
    also has its three parcels in reverse order in the flat image."""
    n = len(section) // 2 * 2
    out = bytearray(section[:n])
    out[0::2], out[1::2] = section[1:n:2], section[0:n:2]
    out = bytes(out)
    if not isa:
        return out
    words = bytearray()
    for o in range(0, len(out) - 5, 6):
        a, b, c = struct.unpack_from("<3H", out, o)
        words += struct.pack("<3H", c, b, a)
    return bytes(words)


def image_windows(data: bytes, width: int = WIDTH) -> set[bytes]:
    """Windows (parcel aligned, at least 3 distinct bytes) of a flat image; all-zero pages are
    skipped without looking at them."""
    out: set[bytes] = set()
    for p in range(0, len(data), PAGE):
        page = data[p : p + PAGE + width]
        if not any(page):
            continue
        out |= windows(page, width)
    return out


def longest_run(hits: list[bool]) -> int:
    """Length of the longest run of consecutive True values."""
    best = cur = 0
    for h in hits:
        cur = cur + 1 if h else 0
        best = max(best, cur)
    return best


def object_stats(blob: bytes, hay: set[bytes], width: int = WIDTH, isa: bool = False) -> dict:
    """Window count, hits, the two control counts (xor 0x5A, and the unswapped byte order, which
    measures how often a window of unrelated code occurs) and the longest run of hits."""
    wins = hits = ctrl = wrong = run = 0
    for raw in elf_exec_sections(blob):
        sec = to_image_order(raw, isa)
        flags = []
        for i in range(0, len(sec) - width + 1, 2):
            w = sec[i : i + width]
            if len(set(w)) < 3:
                flags.append(False)
                continue
            wins += 1
            h = w in hay
            hits += h
            ctrl += bytes(b ^ 0x5A for b in w) in hay
            wrong += raw[i : i + width] in hay
            flags.append(h)
        run = max(run, longest_run(flags))
    return {"windows": wins, "hits": hits, "control": ctrl, "wrong_order": wrong, "run": run}


def build(cces: Path, lib: str, chip: str, opt: str, out: Path) -> int:
    """Runs the vendor `make` for `chip` (for example `489`, `sc573`) and copies the objects."""
    short = cces
    if os.name == "nt":  # the vendor Makefile passes the compiler path to `sh`: no spaces allowed
        import ctypes

        buf = ctypes.create_unicode_buffer(260)
        ctypes.windll.kernel32.GetShortPathNameW(str(cces), buf, 260)
        short = Path(buf.value or str(cces))
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        src = Path(td) / "SHARC" / "lib" / "src"
        src.mkdir(parents=True)
        for d in LIB_DIRS:
            shutil.copytree(cces / "SHARC/lib/src" / d, src / d)
        shutil.copy(cces / "SHARC/lib/src/common.mk", src / "common.mk")
        inc, target = Path(td) / "SHARC" / "include", cces / "SHARC" / "include"
        if os.name == "nt":
            subprocess.run(
                ["cmd", "/c", "mklink", "/J", str(inc), str(target)], capture_output=True
            )
        else:
            inc.symlink_to(target)
        cc = (short / "cc21k.exe").as_posix()
        cmd = [
            (short / "make.exe").as_posix(),
            "-j8",
            f"CHIP={chip}",
            "SI=any",
            f"PART_OPT=-{opt}",
        ]
        cmd += [f"CC21K={cc}", "MAKE_HOST=Windows32"]
        subprocess.run(cmd, cwd=src / LIBS[lib], capture_output=True)
        objs = sorted((src / LIBS[lib]).glob(f"*_{chip}_any/*.doj"))
        for o in objs:
            shutil.copy(o, out / o.name)
        if os.name == "nt" and inc.exists():
            os.rmdir(inc)  # removes the junction, not the headers
    print(f"{len(objs)} objects in {out}")
    return 0 if objs else 1


def search(objdir: Path, images: list[Path], control: str | None, isa: bool = False) -> int:
    hay: set[bytes] = set()
    for img in images:
        hay |= image_windows(img.read_bytes())
    rows = {
        p.name: object_stats(p.read_bytes(), hay, isa=isa) for p in sorted(objdir.glob("*.doj"))
    }
    keys = ("windows", "hits", "control", "wrong_order")
    tot = {k: sum(r[k] for r in rows.values()) for k in keys}
    summary = f"{len(rows)} objects, {tot['windows']} windows, {tot['hits']} hits"
    print(f"{summary}, xor control {tot['control']}, wrong byte order control {tot['wrong_order']}")
    longest = max((r["run"] for r in rows.values()), default=0)
    print(f"longest run of consecutive hits in any object: {longest}")
    hit_rows = sorted(((n, r) for n, r in rows.items() if r["hits"]), key=lambda x: -x[1]["hits"])
    for name, r in hit_rows[:30]:
        print(f"  {name}: {r['windows']} windows, {r['hits']} hits, longest run {r['run']}")
    if control:
        r = rows.get(control)
        print(f"control object {control}: {r}")
        return 0 if r and r["hits"] else 1
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="mode", required=True)
    b = sub.add_parser("build")
    b.add_argument("lib", choices=sorted(LIBS))
    b.add_argument("chip")
    b.add_argument("opt", choices=["O", "Os"])
    b.add_argument("out", type=Path)
    b.add_argument("--cces", default=DEFAULT_CCES)
    s = sub.add_parser("search")
    s.add_argument("objdir", type=Path)
    s.add_argument("images", nargs="+", type=Path)
    s.add_argument("--control")
    s.add_argument("--isa", action="store_true", help="objects are ISA (-nwc) code")
    a = ap.parse_args()
    if a.mode == "build":
        cces = Path(a.cces)
        if not (cces / "cc21k.exe").exists():
            print(f"{cces} has no cc21k.exe: CCES not installed, nothing to build", file=sys.stderr)
            return 0
        return build(cces, a.lib, a.chip, a.opt, a.out)
    return search(a.objdir, a.images, a.control, a.isa)


if __name__ == "__main__":
    sys.exit(main())
