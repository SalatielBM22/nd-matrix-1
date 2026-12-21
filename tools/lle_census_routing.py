"""Scenario routing of the opt-in `smp` census config (derived from the program's layers).

The plain census plays every program on `pno-key`. That scenario only carries organ and synth
voices (PNO jobs); a piano layer needs `smp-key` (SMP chip, SMP bus tap, the program's own
`.npno`) and a layer A sample needs `sy-key` (SY chip, stand-in sample). `scenario_for` picks the
scenario from the sounding layers at the test key (`lle_silent_causes.layer_kinds`), so the choice
is a rule, not a hand-typed list.

Provenance: the rule is EMPIRICAL (reading of `docs/research/lle-silent-programs.md` s2: the 93
`piano` and 28 `scenario` programs). `smp-key` runs 6,000 ticks (the pinned lane run of
`lle_parity_census.LANES`, ASSUMED long enough: the piano pin reproduces at 6,000), the others
12,000. No firmware data is read here.
"""

from __future__ import annotations

import csv
import re
from pathlib import Path

#: Run length per scenario, ticks (`lle_parity_census.LANES`: piano 6,000, the rest 12,000).
TICKS = {"pno-key": 12000, "sy-key": 12000, "smp-key": 6000}


def scenario_for(layers: list[dict]) -> tuple[str, str]:
    """`(scenario, reason)` for sounding layers `[{name, kind}]` of scene I at the test key.

    Piano first (the SMP lane is the one with no other path); then a Sample on synth layer A
    (`sy-key` carries SY words 0 and 1 only, ns4-jejc); everything else stays on `pno-key`.
    """
    names = {lay["name"] for lay in layers}
    if any(n.startswith("piano") for n in names):
        return "smp-key", "piano layer: SMP chip, SMP bus tap and the program's own .npno"
    samples = {lay["name"] for lay in layers if lay["kind"] == "Sample"}
    if "synth_a" in samples:
        return "sy-key", "Sample on synth layer A: SY chip with the stand-in sample"
    return "pno-key", "organ or synth voice (PNO job), or a sample SY does not route (B, C)"


def ticks_for(scenario: str) -> int:
    return TICKS[scenario]


_PIANO_A = re.compile(r'piano_a:\s*Some\("([^"]+)"\)')


def piano_member(render_patch_log: str) -> str | None:
    """Backup entry of piano layer A from the `Sounds:` line of `ns4 render-patch --backup`."""
    m = _PIANO_A.search(render_patch_log)
    return m.group(1) if m else None


def selected_entries(causes_csv: Path, primaries: set[str]) -> list[str]:
    """Entries of the cause CSV (`lle-silent-causes.csv`) whose `primary` is in `primaries`."""
    with causes_csv.open(encoding="utf-8", newline="") as fh:
        return [r["entry"] for r in csv.DictReader(fh) if r["primary"] in primaries]
