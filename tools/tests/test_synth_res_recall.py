import arm_arp_flag_trace as ft
import synth_res_recall as sr


def test_stored_resonance_reads_each_layer_field():
    raw = bytes(700)
    for layer, value in enumerate((5, 100, 127)):
        at = sr.sf.NS4P_SYNTH_OFFSET * 8 + sr.sf.SOUND_BASES[layer] + sr.RES_BIT
        raw = ft.set_bits(raw, at, sr.RES_BITS, value)
    assert [sr.stored_resonance(raw, i) for i in range(3)] == [5, 100, 127]
    assert sr.rows_of("p", raw, {2: 127, 0: 4}) == [("p", 0, 5, 4), ("p", 2, 127, 127)]


def test_cell_knob_rounds_the_q16_cell():
    assert sr.cell_knob(100 << 16) == 100
    assert sr.cell_knob((100 << 16) - 1) == 100
    assert sr.cell_knob(0) == 0
