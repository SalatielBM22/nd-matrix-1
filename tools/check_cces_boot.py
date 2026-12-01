#!/usr/bin/env python3
"""Compares ADI's loader kernels and start-up code with the boot assumptions of the model.

    python tools/check_cces_boot.py kernels IMAGE [--cces DIR]
    python tools/check_cces_boot.py vectors SRAM_IMAGE [--cces DIR]
    python tools/check_cces_boot.py windows IMAGE... [--cces DIR]

Reads the loader kernels `SHARC/ldr/*.dxe` and assembles `SHARC/lib/src/crt_src/{214xx_hdr,
SC5XX_hdr,int_vector_code_214xx,int_vector_code_SC5XX}.asm` with `easm21k` in a temporary directory
(vendor files are never copied into the repository, D20, D128). Only counts, word indexes and
file names are printed; no vendor words or firmware bytes.

* `kernels`: the first 256 ISA words of a SY1SY2 or SMP image (the boot kernel) against every
  loader kernel with a `seg_ldr` section: words identical, identical non-zero, indexes that differ.
* `vectors`: the 48-bit words of the vector table (`--at` byte offset of a flat 2157x SRAM image,
  default `0x240000`) against ADI's `int_vector_code_SC5XX` listing, slot class by slot class.
* `windows`: every 8-byte window of the executable sections of the assembled start-up files at
  every parcel offset, searched byte for byte in the images (control: windows xor-ed with 0x5A).
"""

import argparse
import re
import struct
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

DEFAULT_CCES = "C:/Analog Devices/CrossCore Embedded Studio 2.12.1"
CRT = "SHARC/lib/src/crt_src"
CRT_FILES = [
    ("214xx_hdr", "ADSP-21489", []),
    ("int_vector_code_214xx", "ADSP-21489", []),
    ("SC5XX_hdr", "ADSP-21571", ["-D_TARGET_CORE=1"]),
    ("int_vector_code_SC5XX", "ADSP-21571", []),
]
ZERO_WORD = "0" * 12
LINE = re.compile(r"^([0-9a-f]{8})\s+([0-9a-f]{12})\s+(.*)$", re.M)


def isa_words(image: bytes, offset: int, count: int) -> list[str]:
    """`count` 48-bit ISA words as 12 hex digits; the file holds the least significant parcel
    first (`sharc-sy1sy2-smp.md` s3), the listing prints the most significant first."""
    out = []
    for k in range(count):
        lo, mid, hi = struct.unpack_from("<3H", image, offset + 6 * k)
        out.append(f"{hi:04x}{mid:04x}{lo:04x}")
    return out


def parse_listing(text: str) -> list[tuple[int, str, str]]:
    """`(address, 12 hex digits, instruction text)` of an `elfdump -ns SECTION` listing."""
    return [(int(m.group(1), 16), m.group(2), m.group(3).strip()) for m in LINE.finditer(text)]


def compare_words(fw: list[str], ref: dict[int, str]) -> dict:
    """Word-by-word comparison of a firmware kernel with a reference `{index: word}`."""
    idx = sorted(k for k in ref if k < len(fw))
    same = [k for k in idx if ref[k] == fw[k]]
    return {
        "words": len(idx),
        "identical": len(same),
        "identical_nonzero": sum(ref[k] != ZERO_WORD for k in same),
        "different": [k for k in idx if ref[k] != fw[k]],
    }


def pair_identical(a: dict[int, str], b: dict[int, str]) -> int:
    """Words at the same index that two kernels share."""
    return sum(1 for k in a if b.get(k) == a[k])


def runs(indexes: list[int]) -> list[tuple[int, int]]:
    """Consecutive indexes folded into `(first, last)` ranges."""
    out: list[tuple[int, int]] = []
    for k in indexes:
        if out and out[-1][1] == k - 1:
            out[-1] = (out[-1][0], k)
        else:
            out.append((k, k))
    return out


def slot_class(word: str) -> str:
    """`nop`, `rti`, `jump` (absolute or PC-relative, any target) or the first 4 hex digits."""
    if word == ZERO_WORD:
        return "nop"
    if word[:4] == "0b3e":
        return "rti"
    if word[:3] in ("063", "073"):
        return "jump"
    return word[:4]


def elf_exec_sections(blob: bytes) -> list[bytes]:
    """Bytes of the `SHF_EXECINSTR` sections of a 32-bit little-endian ELF object."""
    shoff, shentsize, shnum = (
        struct.unpack_from("<I", blob, 0x20)[0],
        40,
        struct.unpack_from("<H", blob, 0x30)[0],
    )
    out = []
    for i in range(shnum):
        _n, typ, flags, _a, off, size = struct.unpack_from("<6I", blob, shoff + i * shentsize)
        if typ == 1 and flags & 4 and size:
            out.append(blob[off : off + size])
    return out


def windows(section: bytes, width: int = 8, step: int = 2) -> set[bytes]:
    """Windows at every parcel offset with at least 3 distinct bytes."""
    return {
        section[i : i + width]
        for i in range(0, len(section) - width + 1, step)
        if len(set(section[i : i + width])) >= 3
    }


def search(wins: set[bytes], haystack: bytes) -> int:
    """Number of windows that occur in `haystack`."""
    return sum(w in haystack for w in wins)


def assemble(cces: Path, name: str, proc: str, extra: list[str], out: Path) -> bool:
    """Runs `easm21k` on one `crt_src` file; True when an object file was produced."""
    inc = [
        f"-I{cces / p}"
        for p in ("SHARC/lib/src/libc_src", "SHARC/lib/src/libcc_src", "SHARC/include", CRT)
    ]
    cmd = [
        str(cces / "easm21k.exe"),
        "-proc",
        proc,
        "-si-revision",
        "any",
        *extra,
        *inc,
        "-o",
        str(out),
        str(cces / CRT / f"{name}.asm"),
    ]
    subprocess.run(cmd, capture_output=True, text=True)
    return out.exists()


def elfdump(cces: Path, section: str, path: Path) -> str:
    r = subprocess.run(
        [str(cces / "elfdump.exe"), "-ns", section, str(path)], capture_output=True, text=True
    )
    return r.stdout


def cmd_kernels(cces: Path, image: Path) -> int:
    fw = isa_words(image.read_bytes(), 0, 256)
    rows, refs = [], {}
    for dxe in sorted((cces / "SHARC/ldr").glob("**/*.dxe")):
        words = parse_listing(elfdump(cces, "seg_ldr", dxe))
        if len(words) < 50:
            continue
        base = words[0][0]
        ref = {a - base: w for a, w, _ in words}
        refs[dxe.stem] = ref
        rows.append((dxe.stem, hex(base), compare_words(fw, ref)))
    rows.sort(key=lambda r: -r[2]["identical"])
    print(f"{'kernel':<18}{'base':<10}{'words':>6}{'identical':>10}{'nonzero':>8}")
    for name, base, r in rows:
        print(f"{name:<18}{base:<10}{r['words']:>6}{r['identical']:>10}{r['identical_nonzero']:>8}")
    best = rows[0]
    tied = [r[0] for r in rows if r[2]["identical"] == best[2]["identical"]]
    print(f"tied best ({best[2]['identical']} identical): {tied}")
    for a, b in ((a, b) for i, a in enumerate(tied) for b in tied[i + 1 :]):
        print(f"  {a} and {b}: {pair_identical(refs[a], refs[b])} identical words")
    diff = [(hex(a), hex(b)) for a, b in runs(best[2]["different"])]
    print(f"{best[0]} differing word index ranges: {diff}")
    return 0


def cmd_vectors(cces: Path, sram: Path, at: int) -> int:
    with tempfile.TemporaryDirectory() as td:
        obj = Path(td) / "iv.doj"
        if not assemble(cces, "int_vector_code_SC5XX", "ADSP-21571", [], obj):
            print("easm21k failed", file=sys.stderr)
            return 1
        adi = parse_listing(elfdump(cces, "iv_code", obj))
    fw = isa_words(sram.read_bytes(), at, len(adi))
    ca, cf = Counter(slot_class(w) for _, w, _ in adi), Counter(slot_class(w) for w in fw)
    print(f"slots {len(adi)} (ADI) / {len(fw)} (firmware)")
    print("ADI classes:", dict(ca))
    print("firmware classes:", dict(cf))
    print("ADI jump slots:", [k for k, (_, w, _) in enumerate(adi) if slot_class(w) == "jump"])
    print(
        "firmware slot 5 class:", slot_class(fw[5]), "absolute jump" if fw[5][:3] == "063" else ""
    )
    return 0


def cmd_windows(cces: Path, images: list[Path]) -> int:
    hay = b"".join(p.read_bytes() for p in images)
    with tempfile.TemporaryDirectory() as td:
        for name, proc, extra in CRT_FILES:
            obj = Path(td) / f"{name}.doj"
            if not assemble(cces, name, proc, extra, obj):
                print(f"{name}: not assembled")
                continue
            wins = set().union(*(windows(s) for s in elf_exec_sections(obj.read_bytes())))
            ctrl = {bytes(b ^ 0x5A for b in w) for w in wins}
            hits, chance = search(wins, hay), search(ctrl, hay)
            print(f"{name}: {len(wins)} windows, {hits} hits, control {chance}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("mode", choices=["kernels", "vectors", "windows"])
    ap.add_argument("image", nargs="+", type=Path)
    ap.add_argument("--cces", default=DEFAULT_CCES)
    ap.add_argument("--at", default="0x240000", help="vector table byte offset (vectors)")
    args = ap.parse_args()
    cces = Path(args.cces)
    if not (cces / "easm21k.exe").exists():
        print(f"{cces} has no easm21k.exe: CCES not installed, nothing to check", file=sys.stderr)
        return 0
    if args.mode == "kernels":
        return cmd_kernels(cces, args.image[0])
    if args.mode == "vectors":
        return cmd_vectors(cces, args.image[0], int(args.at, 0))
    return cmd_windows(cces, args.image)


if __name__ == "__main__":
    sys.exit(main())
