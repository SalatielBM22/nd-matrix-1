"""Known probe artefacts of the census diff (`docs/research/sharc-seq/census_diff.py`)."""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "docs", "research", "sharc-seq"))
sys.path.insert(0, os.path.join(HERE, ".."))

import census_diff as cd  # noqa: E402


def test_offsets_that_leave_the_scratch_table_are_not_probed():
    assert cd.out_of_table("r6=dm(0x183,i7)")
    assert cd.out_of_table("r6=dm(0x204,i7)")
    assert not cd.out_of_table("r6=dm(0x10,i7)")
    assert not cd.out_of_table("r3=dm(0xffffffe6,i0)")
    assert cd.out_of_table("r3=dm(0xfffffe00,i0)")
    assert not cd.out_of_table("r0=dm(i6,m2)")


def test_simd_mr_reads_are_artefacts_but_scalar_ones_are_not():
    simd = [k for k, m in enumerate(cd.MODES) if m & 0x200000]
    scalar = [k for k, m in enumerate(cd.MODES) if not m & 0x200000]
    assert simd and scalar
    assert cd.mr_twin_artefact("r0=mr0f", simd[0])
    assert cd.mr_twin_artefact("r4=MRF+r1*r3(ssf)", simd[0])
    assert not cd.mr_twin_artefact("r0=mr0f", scalar[0])
    assert not cd.mr_twin_artefact("r0=r1+r2", simd[0])
