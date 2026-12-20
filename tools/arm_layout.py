#!/usr/bin/env python3
"""Find the ARM0 harness addresses of any Nord Stage 4 OS image (`bank0_CODE.bin`).

The OS is recompiled for every release, so every function and data cell of the Unicorn harness
(`arm_emu.py`, `arm_boot.py`, `arm_boot_full.py`, `arm_steady.py`, `arm_panel.py`,
`arm_dsp_return.py`) moves. This module reads them from the image instead: the anchor table
`crates/nord-arm/src/machine/layout/anchors.txt` (shared with the Rust `Layout::resolve`, same
hash, same result) holds a hash of a masked instruction window per address; `discover` finds the
window, `bind` rebinds the harness constants to the addresses of the loaded image.

    python tools/arm_layout.py show target/fw_unpacked/bank0_CODE.bin

Masks, hash and the init array rule are described in `crates/nord-arm/src/machine/layout/scan.rs`
and `discover.rs`; `docs/research/arm-layout-discovery.md` has the evidence. Derived values only:
the table stores hashes, no firmware word (D20, D128).
"""

from __future__ import annotations

import argparse
import csv
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np

LOAD_BASE = 0xC000_0000
BASE = 0x0000_0100_0000_01B3
MOD = 1 << 64
WILD = 1 << 32
# EMPIRICAL: first entry of the init array (`arm_emu.INIT_ENTRY`); occurs once per image.
INIT_ENTRY = 0xC000_02A4
# VERIFIED: `flow_control` of the v1.66 image (`arm_emu.FLOW_CONTROL`); `bind` compares against it.
V166_FLOW_CONTROL = 0xC006_CA48
# Images shorter than this are synthetic stubs, not an OS (as `REAL_IMAGE_MIN` in Rust).
REAL_IMAGE_MIN = 1 << 20
LEGACY_MAP_FILE = (
    Path(__file__).resolve().parent.parent / "docs/research/data/arm-addr-v166-v168.csv"
)
# Attribute set on a module once its v1.66 literals were translated (a second `bind` must not
# translate the already translated values again: a v1.68 address can equal a v1.66 key).
TRANSLATED_FLAG = "_ARM_LEGACY_TRANSLATED"
ANCHORS_FILE = (
    Path(__file__).resolve().parent.parent / "crates/nord-arm/src/machine/layout/anchors.txt"
)
CODE_NAMES = (
    "flow_control operator_new mmu_enable_mcr dsp_download spi_download_block logger "
    "board_config_query event_insert text_measure spi_transfer spi_count_check app_thunk "
    "main_loop spi_read4 spi_read2 detect_start detect_end wait_start wait_end board_attach "
    "file_read dir_lookup sound_loader sound_select gpio_poll_pc status_poll_pc"
).split()
CELL_NAMES = ("port_object_ptr", "comm_table", "irq_table")
INIT_NAMES = tuple(f"init_array{i}" for i in range(4))
FIELD_NAMES = (*CODE_NAMES, *CELL_NAMES, *INIT_NAMES, "sound_manager_vtable")

# Harness constants (module -> {constant: field}) that `bind` rewrites. The values written in
# the modules are the v1.66 reference addresses.
BINDINGS: dict[str, dict[str, str]] = {
    "arm_emu": {
        "FLOW_CONTROL": "flow_control",
        "PORT_OBJECT_PTR": "port_object_ptr",
        "COMM_TABLE": "comm_table",
    },
    "arm_boot": {
        "APP_THUNK": "app_thunk",
        "LOGGER": "logger",
        "SPI_DOWNLOAD_BLOCK": "spi_download_block",
        "DSP_DOWNLOAD": "dsp_download",
        "BOARD_CONFIG_QUERY": "board_config_query",
        "MMU_ENABLE_MCR": "mmu_enable_mcr",
        "OPERATOR_NEW": "operator_new",
    },
    "arm_boot_full": {
        "EVENT_INSERT": "event_insert",
        "SPI_TRANSFER": "spi_transfer",
        "SPI_COUNT_CHECK": "spi_count_check",
    },
    "arm_steady": {"MAIN_LOOP": "main_loop", "IRQ_TABLE": "irq_table"},
    "arm_dsp_return": {
        "SPI_READ4": "spi_read4",
        "SPI_READ2": "spi_read2",
        "SPI_READN": "spi_transfer",
        "COMM_TABLE": "comm_table",
    },
    "arm_bulk_tables": {
        "DSP_DOWNLOAD": "dsp_download",
        "SPI_DOWNLOAD_BLOCK": "spi_download_block",
        "SPI_TRANSFER": "spi_transfer",
        "FILE_READ": "file_read",
    },
}


class LayoutError(Exception):
    """The image is not an OS the anchors can read."""


@dataclass(frozen=True)
class Anchor:
    kind: str  # "code" or "cell"
    name: str
    length: int
    hash: int


def parse_anchors(text: str) -> list[Anchor]:
    """Parse the anchor table (blank lines and `#` comments skipped)."""
    out = []
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#")[0].strip()
        if not line:
            continue
        f = line.split()
        if len(f) != 4 or f[0] not in ("code", "cell"):
            raise ValueError(f"anchors line {n}: expected `code|cell name len hash`: {line}")
        out.append(Anchor(f[0], f[1], int(f[2]), int(f[3], 16)))
    return out


def load_anchors(path: Path = ANCHORS_FILE) -> list[Anchor]:
    return parse_anchors(path.read_text())


def mask_words(words: np.ndarray) -> np.ndarray:
    """Masked words: `B`/`BL` offsets cleared, address-like words replaced by `WILD`."""
    w = words.astype(np.uint64)
    m = w.copy()
    branch = ((w >> np.uint64(25)) & np.uint64(7)) == np.uint64(5)
    addr = ((w >= 0xC0000000) & (w < 0xC0600000)) | ((w >= 0x80000000) & (w < 0x80100000))
    m[branch] = w[branch] & np.uint64(0xFF000000)
    m[addr & ~branch] = np.uint64(WILD)
    return m


class Image:
    """Words of one image with a prefix hash: any window hashes in O(1)."""

    def __init__(self, code: bytes) -> None:
        n = len(code) // 4
        self.words = np.frombuffer(code[: 4 * n], dtype="<u4").astype(np.uint64)
        m = mask_words(self.words)
        inv = pow(BASE, -1, MOD)
        one, zero = np.array([1], dtype=np.uint64), np.array([0], dtype=np.uint64)
        with np.errstate(over="ignore"):
            pw = np.concatenate([one, np.cumprod(np.full(n - 1, BASE, dtype=np.uint64))])
            self.inv = np.concatenate([one, np.cumprod(np.full(n - 1, inv, dtype=np.uint64))])
            self.prefix = np.concatenate([zero, np.cumsum(m * pw, dtype=np.uint64)])

    def __len__(self) -> int:
        return len(self.words)

    def hash_at(self, pos: int, length: int) -> int | None:
        end = pos + length
        if length <= 0 or end > len(self):
            return None
        with np.errstate(over="ignore"):
            return int((self.prefix[end] - self.prefix[pos]) * self.inv[pos])

    def find(self, length: int, h: int) -> list[int]:
        n = len(self) - length + 1
        if length <= 0 or n <= 0:
            return []
        with np.errstate(over="ignore"):
            hs = (self.prefix[length : length + n] - self.prefix[:n]) * self.inv[:n]
        return [int(p) for p in np.nonzero(hs == np.uint64(h))[0]]

    def ldr_literal(self, pos: int) -> int | None:
        """The literal loaded by `ldr rX, [pc, #+imm]` at `pos`, else None."""
        if not 0 <= pos < len(self):
            return None
        w = int(self.words[pos])
        if (w >> 16) & 0xFFF != 0x59F:
            return None
        lit = pos + 2 + (w & 0xFFF) // 4
        return int(self.words[lit]) if lit < len(self) else None


@dataclass
class Discovery:
    found: dict[str, int] = field(default_factory=dict)
    why: dict[str, str] = field(default_factory=dict)


def _code(img: Image, anchors: list[Anchor], name: str) -> int:
    lines = [a for a in anchors if a.name == name and a.kind == "code"]
    if not lines:
        raise LookupError("no anchor in the table")
    hits = img.find(lines[0].length, lines[0].hash)
    if len(hits) == 1:
        return LOAD_BASE + 4 * hits[0]
    if not hits:
        raise LookupError(f"window of {lines[0].length} words not found")
    raise LookupError(f"window of {lines[0].length} words matches {len(hits)} places")


def _cell(img: Image, anchors: list[Anchor], name: str) -> int:
    lines = [a for a in anchors if a.name == name and a.kind == "cell"]
    if not lines:
        raise LookupError("no anchor in the table")
    values = []
    for a in lines:
        hits = img.find(a.length, a.hash)
        if len(hits) == 1:
            lit = img.ldr_literal(hits[0])
            if lit is None:
                raise LookupError("a witness window does not start at a literal load")
            values.append(lit)
    if len(values) < min(len(lines), 2):
        raise LookupError(f"only {len(values)} of {len(lines)} witnesses found")
    if len(set(values)) > 1:
        raise LookupError("witnesses disagree: " + ", ".join(f"{v:#x}" for v in values))
    return values[0]


def find_init_array(img: Image) -> list[int]:
    """The unique run `[INIT_ENTRY, f1, f2, f3]` of word aligned in-image addresses."""
    end = LOAD_BASE + 4 * len(img)
    runs = []
    for p in np.nonzero(img.words == np.uint64(INIT_ENTRY))[0]:
        r = [int(x) for x in img.words[int(p) : int(p) + 4]]
        if len(r) == 4 and all(a & 3 == 0 and LOAD_BASE + 0x1000 <= a < end for a in r[1:]):
            if len(set(r[1:])) == 3:
                runs.append(r)
    if len(runs) != 1:
        raise LookupError(f"{len(runs)} init arrays start with {INIT_ENTRY:#x}")
    return runs[0]


def discover(code: bytes, anchors: list[Anchor] | None = None) -> Discovery:
    """Find every field of `anchors` (default: the shipped table) in `code`."""
    anchors = load_anchors() if anchors is None else anchors
    img, d = Image(code), Discovery()
    for names, fn in ((CODE_NAMES, _code), (CELL_NAMES, _cell)):
        for name in names:
            try:
                d.found[name] = fn(img, anchors, name)
            except LookupError as e:
                d.why[name] = str(e)
    try:
        for i, a in enumerate(find_init_array(img)):
            d.found[f"init_array{i}"] = a
    except LookupError as e:
        d.why.update({n: str(e) for n in INIT_NAMES})
    loader = d.found.get("sound_loader")
    if loader is None:
        d.why["sound_manager_vtable"] = "sound_loader not found"
    else:
        hits = [int(p) for p in np.nonzero(img.words == np.uint64(loader))[0]]
        if len(hits) == 1:
            d.found["sound_manager_vtable"] = LOAD_BASE + 4 * hits[0]
        else:
            d.why["sound_manager_vtable"] = f"sound_loader {loader:#x} appears {len(hits)} times"
    return d


@dataclass(frozen=True)
class Layout:
    """Addresses of one image, by field name (`FIELD_NAMES`)."""

    fields: dict[str, int]

    def __getattr__(self, name: str) -> int:
        try:
            return self.fields[name]
        except KeyError:
            raise AttributeError(name) from None

    @property
    def init_array(self) -> tuple[int, ...]:
        return tuple(self.fields[n] for n in INIT_NAMES)

    @property
    def detect_range(self) -> tuple[int, int]:
        return (self.fields["detect_start"], self.fields["detect_end"])

    @property
    def wait_loop(self) -> tuple[int, int]:
        return (self.fields["wait_start"], self.fields["wait_end"])


def resolve(code: bytes, anchors: list[Anchor] | None = None) -> Layout:
    """The layout of `code`; `LayoutError` names every field that was not found."""
    d = discover(code, anchors)
    missing = [n for n in FIELD_NAMES if n not in d.found]
    if missing:
        raise LayoutError(
            f"unsupported Nord OS image ({len(code)} bytes): "
            + "; ".join(f"{n}: {d.why.get(n, 'not found')}" for n in missing)
            + ". Regenerate crates/nord-arm/src/machine/layout/anchors.txt (`arm-layout anchors`)."
        )
    return Layout(dict(d.found))


def load_legacy_map(path: Path = LEGACY_MAP_FILE) -> dict[int, int | None]:
    """v1.66 address -> v1.68 address (None: no unique match) of `arm-addr-v166-v168.csv`."""
    table: dict[int, int | None] = {}
    with path.open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            table[int(row["v166"], 16)] = int(row["v168"], 16) if row["v168"] else None
    return table


def translate_value(value: object, table: dict[int, int | None]) -> object:
    """`value` with every v1.66 address of `table` replaced (ints and plain containers)."""
    if isinstance(value, bool):
        return value
    if isinstance(value, int):
        new = table.get(value)
        return value if new is None else new
    if isinstance(value, (tuple, list, set, frozenset)):
        return type(value)(translate_value(v, table) for v in value)
    if isinstance(value, dict):
        return {translate_value(k, table): translate_value(v, table) for k, v in value.items()}
    return value


def translate_modules(
    mods: dict[str, object], table: dict[int, int | None] | None = None
) -> tuple[int, list[str]]:
    """Rebind the module level v1.66 literals of the probe scripts to v1.68.

    Returns `(constants changed, "module.NAME" of every constant that still holds an address
    with no v1.68 equivalent)`. Only module level assignments are reached: an address written
    inline in a function body, or computed from another one, stays at its v1.66 value.
    """
    table = load_legacy_map() if table is None else table
    changed, stale = 0, []
    for modname, mod in mods.items():
        if mod is None or getattr(mod, TRANSLATED_FLAG, False):
            continue
        for name, value in list(vars(mod).items()):
            if name.startswith("__") or isinstance(value, type(sys)):
                continue
            if callable(value):
                changed += _translate_defaults(value, modname, table)
                continue
            new = translate_value(value, table)
            if new != value:
                setattr(mod, name, new)
                changed += 1
            if _holds_unmapped(value, table):
                stale.append(f"{modname}.{name}")
        setattr(mod, TRANSLATED_FLAG, True)
    return changed, stale


def _translate_defaults(obj: object, modname: str, table: dict[int, int | None]) -> int:
    """Translate the default argument values of a function or of a class's methods.

    A default (`def f(base=HOOK_BASE)`) is evaluated when the function is defined, so rebinding
    the module constant afterwards does not reach it. Only objects defined in `modname` count.
    """
    if getattr(obj, "__module__", None) not in (modname, "__main__"):
        return 0
    n = 0
    if isinstance(obj, type):
        for member in vars(obj).values():
            fn = getattr(member, "__func__", member)
            if callable(fn) and not isinstance(fn, type):
                n += _translate_defaults(fn, modname, table)
        return n
    defaults = getattr(obj, "__defaults__", None)
    if defaults:
        new = translate_value(defaults, table)
        if new != defaults:
            obj.__defaults__ = new  # type: ignore[attr-defined]
            n += 1
    kw = getattr(obj, "__kwdefaults__", None)
    if kw:
        new_kw = translate_value(kw, table)
        if new_kw != kw:
            obj.__kwdefaults__ = new_kw  # type: ignore[attr-defined]
            n += 1
    return n


def _holds_unmapped(value: object, table: dict[int, int | None]) -> bool:
    if isinstance(value, bool):
        return False
    if isinstance(value, int):
        return value in table and table[value] is None
    if isinstance(value, (tuple, list, set, frozenset)):
        return any(_holds_unmapped(v, table) for v in value)
    if isinstance(value, dict):
        return any(_holds_unmapped(k, table) or _holds_unmapped(v, table) for k, v in value.items())
    return False


def probe_modules(extra: dict[str, object] | None = None) -> dict[str, object]:
    """The loaded `arm_*` probe scripts (plus a script run as `__main__`, plus `extra`)."""
    mods: dict[str, object] = {
        n: m for n, m in sys.modules.items() if n.startswith("arm_") and n != "arm_layout"
    }
    main = sys.modules.get("__main__")
    stem = Path(getattr(main, "__file__", None) or "").stem
    if main is not None and stem.startswith("arm_") and stem != "arm_layout":
        mods[stem] = main
    mods.update(extra or {})
    return mods


def bind(
    code: bytes, extra: dict[str, object] | None = None, strict: bool = False
) -> Layout | None:
    """Rebind the harness constants (`BINDINGS`) of the imported modules to `code`'s addresses.

    `extra` maps a module name to a module object that is not in `sys.modules` under that name
    (a script run as `__main__`). Returns None, leaving every constant at its v1.66 reference
    value, for a synthetic stub (shorter than `REAL_IMAGE_MIN`, or all zero in its first 64 KB).
    An image of real size that cannot be resolved raises `LayoutError` when `strict`, else prints
    the reason on stderr and keeps the v1.66 addresses (the Python unit tests build synthetic
    blobs of several MB; the Rust `Machine` refuses such an image, `Stop::UnknownImage`).
    """
    if len(code) < REAL_IMAGE_MIN or not np.any(np.frombuffer(code[: 1 << 16], dtype=np.uint8)):
        return None
    try:
        layout = resolve(code)
    except LayoutError as e:
        if strict:
            raise
        print(f"arm_layout: {e} Keeping the v1.66 addresses.", file=sys.stderr)
        return None
    mods = {**{n: sys.modules.get(n) for n in (*BINDINGS, "arm_panel")}, **(extra or {})}
    # a harness script run as `python tools/arm_steady.py` is the module `__main__`
    main = sys.modules.get("__main__")
    stem = Path(getattr(main, "__file__", None) or "").stem
    if main is not None and stem in (*BINDINGS, "arm_panel"):
        mods[stem] = mods.get(stem) or main
    legacy = layout.fields["flow_control"] != V166_FLOW_CONTROL
    if legacy:
        # first the literals of every probe script, then the harness constants (which win)
        table = load_legacy_map()
        if layout.fields["flow_control"] == table.get(V166_FLOW_CONTROL):
            changed, stale = translate_modules(probe_modules(extra), table)
            print(
                f"arm_layout: v1.68 image: {changed} module level v1.66 constants translated"
                + (f"; no v1.68 equivalent for {', '.join(stale)}" if stale else ""),
                file=sys.stderr,
            )
        else:
            print(
                "arm_layout: an OS image other than v1.66 and v1.68; a script with its own "
                "0xC0xxxxxx literals (docs/research/arm-layout-discovery.md s3) is v1.66 only",
                file=sys.stderr,
            )
    for modname, consts in BINDINGS.items():
        mod = mods.get(modname)
        if mod is None:
            continue
        for const, name in consts.items():
            setattr(mod, const, layout.fields[name])
    full, panel = mods.get("arm_boot_full"), mods.get("arm_panel")
    if full is not None:
        full.INIT_ARRAY = layout.init_array
        full.TEXT_MEASURE = (layout.fields["text_measure"],)
    if panel is not None:
        panel.DETECT_RANGE = layout.detect_range
        panel.WAIT_LOOP = layout.wait_loop
    return layout


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("command", choices=["show"])
    ap.add_argument("code", type=Path, nargs="+", help="bank0_CODE.bin")
    ns = ap.parse_args(argv)
    rc = 0
    for path in ns.code:
        code = path.read_bytes()
        print(f"{path}: {len(code)} bytes")
        try:
            lay = resolve(code)
        except LayoutError as e:
            print(f"  {e}")
            rc = 1
            continue
        for n in FIELD_NAMES:
            print(f"  {n:<20} {lay.fields[n]:#010x}")
    return rc


if __name__ == "__main__":
    sys.exit(main())
