import random

import fx_wired_words_golden as g


def test_delay_context_has_the_ping_pong_matrix_settled() -> None:
    ctx = g.delay_context()
    assert ctx[-0x18] == ctx[-0x10] and ctx[-0x15] == ctx[-0xD]
    assert ctx[-0x1B] == 0 and ctx[-0x1A] == 0
    assert ctx[-0xB] == g.BP_A1 and ctx[-0xA] == g.BP_A2


def test_cases_and_blocks_are_deterministic_and_shaped() -> None:
    cases, dumps, inputs = g.delay_cases()
    assert len(cases) == len(inputs) == g.DELAY_CALLS and len(dumps) == 8
    assert g.delay_inputs(random.Random(g.SEED)) == inputs
    blocks = g.comp_blocks(random.Random(g.SEED))
    assert len(blocks) == g.COMP_BLOCKS and all(len(b) == 8 for b in blocks)
    assert g.comp_context()[-0x20] == g.FAST_ATTACK


def test_rust_output_lists_both_sets() -> None:
    text = g.rust({"sends": [1, 2]}, {"output": [3]})
    assert "DLY_SENDS: [u32; 2]" in text and "CMP_OUTPUT: [u32; 1]" in text
