#!/usr/bin/env python3
"""Change one ASSUMED value of the LLE ARM harness at a time and report what the lane output does.

Audit rows A01, A03, A18, A19 (`docs/research/lle-assumption-audit.md` section 5). Each mutation is
one exact text replacement in the source tree. For each, the tool rebuilds `lle_engine_run` and
`arm-poll-census`, runs both on local-only images, restores the file and prints which digests moved
against the unmodified build. A moved digest is a delta, not a cause and not a hardware claim.

Run it on a scratch worktree, never on a tree with uncommitted work in the mutated files:

    git worktree add ../sens HEAD
    python tools/lle_sensitivity.py --tree ../sens --images target/lle168 --out sens.tsv

`--images` is the image directory of `lle_engine_run` (`nord_lle::load`); its `arm/` holds
`bank0_CODE.bin`, `bank0_SRAM.bin` and `eeprom.bin` (`arm-tick-census run --save-eeprom`).
"""

from __future__ import annotations

import argparse
import re
import subprocess
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

ARM = "crates/nord-arm/src/"
BOOT = ARM + "machine/boot.rs"
HOOKS = ARM + "machine/hooks.rs"
POLL = ARM + "machine/poll.rs"
REGS = ARM + "machine/regs.rs"
SYSBUS = ARM + "machine/sysbus.rs"


@dataclass(frozen=True)
class Mutation:
    name: str
    file: str
    old: str
    new: str


def _hook(name: str, field: str, old: str, new: str) -> Mutation:
    line = f"self.add_hook(self.layout.{field}, {old});"
    return Mutation(name, BOOT, line, line.replace(f", {old})", f", {new})") if new else "")


MUTATIONS: tuple[Mutation, ...] = (
    Mutation("chunk_100k", BOOT, "CHUNK: u64 = 200_000;", "CHUNK: u64 = 100_000;"),
    Mutation("chunk_400k", BOOT, "CHUNK: u64 = 200_000;", "CHUNK: u64 = 400_000;"),
    Mutation(
        "boot_budget_300m",
        "crates/nord-lle/src/arm.rs",
        "BOOT_BUDGET: u64 = 1_500_000_000;",
        "BOOT_BUDGET: u64 = 300_000_000;",
    ),
    Mutation("ram_size_32m", BOOT, "RAM_SIZE: u32 = 0x0100_0000;", "RAM_SIZE: u32 = 0x0200_0000;"),
    Mutation("fake_size_256k", BOOT, "FAKE_SIZE: u32 = 0x2_0000;", "FAKE_SIZE: u32 = 0x4_0000;"),
    Mutation(
        "heap_base_94", BOOT, "HEAP_BASE: u32 = 0x9000_0000;", "HEAP_BASE: u32 = 0x9400_0000;"
    ),
    Mutation("pad_all_0", BOOT, "PAD: [u8; 5] = [1, 1, 1, 0, 0];", "PAD: [u8; 5] = [0; 5];"),
    Mutation("pad_all_1", BOOT, "PAD: [u8; 5] = [1, 1, 1, 0, 0];", "PAD: [u8; 5] = [1; 5];"),
    Mutation("tick_step_1000", SYSBUS, "tick_step: 5000,", "tick_step: 1000,"),
    Mutation("tick_step_20000", SYSBUS, "tick_step: 5000,", "tick_step: 20000,"),
    Mutation("poll_limit_20", POLL, "POLL_LIMIT: u32 = 40;", "POLL_LIMIT: u32 = 20;"),
    Mutation("poll_limit_80", POLL, "POLL_LIMIT: u32 = 40;", "POLL_LIMIT: u32 = 80;"),
    Mutation(
        "poll_values_reversed_head",
        POLL,
        "    0xFFFF_FFFF,\n    0,\n",
        "    0,\n    0xFFFF_FFFF,\n",
    ),
    Mutation("pdin_idle_7", REGS, "PDIN_IDLE: u32 = 0x3;", "PDIN_IDLE: u32 = 0x7;"),
    Mutation("state_mask_7", REGS, "STATE_MASK: u32 = 0x1F;", "STATE_MASK: u32 = 0x7;"),
    Mutation("gpio_banks_4", SYSBUS, "GPIO_BANKS: u32 = 5;", "GPIO_BANKS: u32 = 4;"),
    Mutation("spibuf_reads_1", REGS, "SPI1_SPIBUF => Some(0),", "SPI1_SPIBUF => Some(1),"),
    _hook("flow_control_0", "flow_control", "Hook::Return(1)", "Hook::Return(0)"),
    _hook("dsp_download_1", "dsp_download", "Hook::Return(0)", "Hook::Return(1)"),
    _hook("dsp_download_removed", "dsp_download", "Hook::Return(0)", ""),
    _hook("spi_download_block_1", "spi_download_block", "Hook::Return(0)", "Hook::Return(1)"),
    _hook("spi_download_block_removed", "spi_download_block", "Hook::Return(0)", ""),
    _hook("logger_1", "logger", "Hook::Return(0)", "Hook::Return(1)"),
    _hook("mmu_skip_removed", "mmu_enable_mcr", "Hook::SkipInsn", ""),
    _hook("spi_count_check_removed", "spi_count_check", "Hook::ZeroR5", ""),
    Mutation("spi_count_r5_1", HOOKS, "self.cpu.r[5] = 0;", "self.cpu.r[5] = 1;"),
    Mutation("board_config_word_1", HOOKS, "self.bus.write32(a, 0);", "self.bus.write32(a, 1);"),
    Mutation(
        "spi_transfer_answers_1",
        HOOKS,
        "self.bus.write32(out, 0);",
        "self.bus.write32(out, 1);",
    ),
    Mutation(
        "board_present_0",
        HOOKS,
        "self.bus.mem.write8(a, 1);\n                self.bus.mem.write8(a.wrapping_add(1), 1);",
        "self.bus.mem.write8(a, 0);\n                self.bus.mem.write8(a.wrapping_add(1), 0);",
    ),
    Mutation(
        "null_call_returns_1",
        HOOKS,
        "self.cpu.r[0] = 0;\n            self.return_to_lr();",
        "self.cpu.r[0] = 1;\n            self.return_to_lr();",
    ),
    Mutation(
        "cp15_cache_type_32k",
        ARM + "cpu/arm.rs",
        "CP15_CACHE_TYPE: u32 = 0x0D15_2152;",
        "CP15_CACHE_TYPE: u32 = 0x0D17_2172;",
    ),
    Mutation(
        "cp15_id_r0p0",
        ARM + "cpu/mod.rs",
        "CP15_ID: u32 = 0x4106_9265;",
        "CP15_ID: u32 = 0x4106_9260;",
    ),
    Mutation("eeprom_page_64", ARM + "machine/i2c.rs", "PAGE: u32 = 128;", "PAGE: u32 = 64;"),
    Mutation("eeprom_page_256", ARM + "machine/i2c.rs", "PAGE: u32 = 128;", "PAGE: u32 = 256;"),
)


@contextmanager
def applied(tree: Path, m: Mutation):
    """Applies `m` under `tree` and restores the file, also on error."""
    path = tree / m.file
    original = path.read_text(encoding="utf-8")
    count = original.count(m.old)
    if count != 1:
        raise ValueError(f"{m.name}: {m.old!r} occurs {count} times in {m.file}")
    path.write_text(original.replace(m.old, m.new), encoding="utf-8")
    try:
        yield
    finally:
        path.write_text(original, encoding="utf-8")


def parse_engine(text: str) -> dict[str, str]:
    """The digests and counters of one `lle_engine_run --delivery` report."""
    out: dict[str, str] = {}
    patterns = {
        "boot_insns": r"ARM0 booted in \S+ \((\d+) virtual insns\)",
        "messages": r"ARM messages (\d+)",
        "arm": r"digest parts: host [0-9a-f]+ arm ([0-9a-f]+)",
        "host": r"digest parts: host ([0-9a-f]+)",
        "order": r"pass-and-order digest ([0-9a-f]+)",
        "content": r"content digest ([0-9a-f]+)",
    }
    for key, pat in patterns.items():
        if found := re.search(pat, text):
            out[key] = found.group(1)
    for node, value in re.findall(r"digest node (\w+) ([0-9a-f]+)", text):
        out[node] = value
    return out


def parse_census(text: str) -> dict[str, str]:
    """The boot length and whole-run message digest of one `arm-poll-census` report."""
    out: dict[str, str] = {}
    if found := re.search(r"^boot: (\w+) .* (\d+) virtual insns", text, re.M):
        out["census_boot"] = f"{found.group(1)} {found.group(2)}"
    if found := re.search(r"^digest ([0-9a-f]+) messages (\d+)", text, re.M):
        out["census_messages"] = f"{found.group(1)} {found.group(2)}"
    return out


CORES = ("pno1", "pno2", "org1", "org2", "sy", "smp", "fx1", "fx2")


def describe(base: dict[str, str], new: dict[str, str]) -> str:
    """Which parts of the output moved; `same` when none did.

    A failed engine run is no measurement. The census also exits 1 when a read is forced after
    the boot and still prints its digest, so its status is listed with what moved.
    """
    if "engine_exit" in new:
        return f"run failed (engine exit {new['engine_exit']})"
    if "host" not in new or "census_messages" not in new:
        return "run did not finish"
    moved = [k for k in ("messages", "content", "order", "host") if base.get(k) != new.get(k)]
    cores = [c for c in CORES if base.get(c) != new.get(c)]
    if cores:
        moved.append(f"cores({','.join(cores)})")
    if base.get("census_messages") != new.get("census_messages"):
        moved.append("census_messages")
    if base.get("boot_insns") != new.get("boot_insns"):
        moved.append(f"boot_insns={new.get('boot_insns')}")
    if base.get("census_exit") != new.get("census_exit"):
        moved.append(f"census_exit={new.get('census_exit', 0)}")
    if not moved and base.get("arm") != new.get("arm"):
        return "same output (ARM state hash differs)"
    return "moved: " + " ".join(moved) if moved else "same"


def run(cmd: list[str], cwd: Path, timeout: int) -> tuple[int | None, str]:
    """Exit status (`None` on timeout) and combined output."""
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, "TIMEOUT"
    return p.returncode, p.stdout + p.stderr


def measure(tree: Path, images: Path, ticks: int) -> dict[str, str]:
    target = tree / "target"
    build = ["cargo", "build", "--release", "-p", "nord-tools", "--target-dir", str(target)]
    build += ["--bin", "lle_engine_run", "--bin", "arm-poll-census"]
    code, log = run(build, tree, 1800)
    if code != 0:
        raise RuntimeError(f"build failed (exit {code}):\n{log[-2000:]}")
    engine_code, engine = run(
        [str(target / "release/lle_engine_run"), "--dir", str(images)]
        + ["--ticks", str(ticks), "--runs", "1", "--delivery"]
        + ["--note-on", "1500:60:100", "--note-off", "3000:60"],
        tree,
        600,
    )
    arm = images / "arm"
    census_code, census = run(
        [str(target / "release/arm-poll-census")]
        + [str(arm / n) for n in ("bank0_CODE.bin", "bank0_SRAM.bin", "eeprom.bin")],
        tree,
        600,
    )
    out = parse_engine(engine) | parse_census(census)
    for key, status in (("engine_exit", engine_code), ("census_exit", census_code)):
        if status != 0:
            out[key] = "timeout" if status is None else str(status)
    return out


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--tree", type=Path, required=True, help="scratch worktree to mutate")
    p.add_argument("--images", type=Path, required=True, help="lle_engine_run image directory")
    p.add_argument("--ticks", type=int, default=4000)
    p.add_argument("--only", nargs="*", help="mutation names")
    p.add_argument("--out", type=Path, help="write the TSV here as well")
    a = p.parse_args(argv)
    tree, images = a.tree.resolve(), a.images.resolve()
    wanted = [m for m in MUTATIONS if not a.only or m.name in a.only]
    base = measure(tree, images, a.ticks)
    rows = [f"baseline\t{' '.join(f'{k}={v}' for k, v in sorted(base.items()))}"]
    print(rows[0], flush=True)
    for m in wanted:
        with applied(tree, m):
            result = describe(base, measure(tree, images, a.ticks))
        rows.append(f"{m.name}\t{result}")
        print(rows[-1], flush=True)
        if a.out:
            a.out.write_text("\n".join(rows) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
