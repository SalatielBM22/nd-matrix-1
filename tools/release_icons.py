"""Cross-platform ND Matrix 1 ('M1') app icon generators for Windows, macOS, and Linux.

Uses only the Python standard library (`struct`, `zlib`) so release packaging works on every
runner without Pillow or Inkscape:
- Linux `.deb` / `.AppImage`: crisp scalable SVG (`APP_SVG_ICON`).
- Windows Inno Setup & shortcuts: multi-size PNG-in-ICO (`build_ico_bytes`, 32/64/128/256 px).
- macOS `.app` bundle: Apple ICNS (`build_icns_bytes`, `ic07` 128 px + `ic08` 256 px PNG chunks).
"""

from __future__ import annotations

import math
import struct
import zlib

APP_SVG_ICON = """<svg xmlns="http://www.w3.org/2000/svg"
     viewBox="0 0 512 512" width="512" height="512">
  <defs>
    <linearGradient id="m1Grad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#38bdf8"/>
      <stop offset="55%" stop-color="#a855f7"/>
      <stop offset="100%" stop-color="#f59e0b"/>
    </linearGradient>
  </defs>
  <rect x="24" y="24" width="464" height="464" rx="112" fill="url(#m1Grad)"/>
  <rect x="28" y="28" width="456" height="456" rx="108"
        fill="none" stroke="#ffffff" stroke-opacity="0.18" stroke-width="4"/>
  <text x="256" y="330" text-anchor="middle"
        font-family="Inter, Segoe UI, -apple-system, Arial, sans-serif"
        font-weight="800" font-size="220" letter-spacing="-10"
        fill="#090b10">M1</text>
</svg>
"""


def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def _is_m1_glyph(nx: float, ny: float) -> bool:
    """Normalized `[0, 1]` geometric 'M1' strokes matching `modern_ui::theme::m1_window_icon`."""
    if not (0.29 <= ny <= 0.71):
        return False
    m_left = 0.21 <= nx <= 0.29
    m_right = 0.53 <= nx <= 0.61
    diag_l = (0.27 <= nx <= 0.43) and abs(ny - (0.29 + (nx - 0.25) * 1.45)) <= 0.038
    diag_r = (0.40 <= nx <= 0.56) and abs(ny - (0.29 + (0.57 - nx) * 1.45)) <= 0.038
    one_stem = 0.70 <= nx <= 0.78
    one_serif = (0.64 <= nx <= 0.71) and (0.32 <= ny <= 0.40)
    return m_left or m_right or diag_l or diag_r or one_stem or one_serif


def _render_rgba(size: int) -> bytes:
    out = bytearray(size * size * 4)
    radius = size * 0.23
    margin = size * 0.047
    half = size * 0.5
    inner_half = half - margin - radius

    for y in range(size):
        fy = y + 0.5
        ny = fy / size
        cy = abs(fy - half) - inner_half
        row_off = y * size * 4
        for x in range(size):
            fx = x + 0.5
            cx = abs(fx - half) - inner_half
            dist = math.hypot(max(cx, 0.0), max(cy, 0.0)) + min(max(cx, cy), 0.0) - radius
            alpha = max(0.0, min(1.0, 0.5 - dist))
            if alpha <= 0.0:
                continue
            if _is_m1_glyph(fx / size, ny):
                r, g, b = 9, 11, 16
            else:
                t = max(0.0, min(1.0, (fx + fy) / (2.0 * size)))
                if t < 0.55:
                    u = t / 0.55
                    r = int(_lerp(56.0, 168.0, u))
                    g = int(_lerp(189.0, 85.0, u))
                    b = int(_lerp(248.0, 247.0, u))
                else:
                    u = (t - 0.55) / 0.45
                    r = int(_lerp(168.0, 245.0, u))
                    g = int(_lerp(85.0, 158.0, u))
                    b = int(_lerp(247.0, 11.0, u))
            i = row_off + x * 4
            out[i] = r
            out[i + 1] = g
            out[i + 2] = b
            out[i + 3] = int(round(alpha * 255.0))
    return bytes(out)


def _png_chunk(tag: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(tag + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)


def build_png_bytes(size: int) -> bytes:
    """Encodes a square `size x size` RGBA PNG of the ND Matrix 1 'M1' icon."""
    rgba = _render_rgba(size)
    stride = size * 4
    raw = b"".join(b"\x00" + rgba[y * stride : (y + 1) * stride] for y in range(size))
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(raw, level=6))
        + _png_chunk(b"IEND", b"")
    )


def build_ico_bytes(sizes: tuple[int, ...] = (32, 64, 128, 256)) -> bytes:
    """Builds a multi-resolution Windows `.ico` file (PNG-encoded entries)."""
    pngs = [(s, build_png_bytes(s)) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    entries = []
    for s, blob in pngs:
        dim = 0 if s >= 256 else s
        entries.append(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)
    return header + b"".join(entries) + b"".join(blob for _, blob in pngs)


def build_icns_bytes() -> bytes:
    """Builds a macOS `.icns` container with 128 px (`ic07`) and 256 px (`ic08`) PNG icons."""
    chunks = []
    for ostype, size in ((b"ic07", 128), (b"ic08", 256)):
        png = build_png_bytes(size)
        chunks.append(ostype + struct.pack(">I", 8 + len(png)) + png)
    body = b"".join(chunks)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body
