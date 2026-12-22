"""Tests for tools/lle_fx1_census.py (program choice, log parsing and gain maths, no firmware)."""

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import lle_fx1_census as t  # noqa: E402


def bits(x: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', x))[0]:08x}"


def log(bus: float, out: float, lane: float, row7: float) -> str:
    probe = "probe fx1:{}+2: peak {:.6f}, first non-zero tick 1, active ticks 9, non-finite 0"
    return "\n".join(
        [
            probe.format("0xc01bc", lane),
            probe.format("0xc0458", bus),
            probe.format("0xc04d8", out),
            probe.format("0xc27ea", row7) + f", last [{bits(row7)} {bits(row7)}]",
        ]
    )


def test_parse_probes_reads_peak_by_address_and_last_words():
    got = t.parse_probes(log(0.4, 0.04, 0.5, 3.25))
    assert got[0xC0458][0] == 0.4
    assert got[0xC27EA][1][0] == 3.25


def test_gains_split_the_chain_into_row_product_and_downstream_factor():
    g = t.gains(t.parse_probes(log(0.4, 0.4 * t.MASTER_GAIN * 0.5, 0.4 / 0.8125, 3.25)))
    assert abs(g["input_gain"] - 0.8125) < 1e-6
    assert abs(g["downstream"] - 0.5) < 1e-4
    assert g["row7"] == 3.25


def test_a_silent_bus_has_no_gains():
    g = t.gains(t.parse_probes(log(0.0, 0.0, 0.0, 3.25)))
    assert g["input_gain"] is None and g["downstream"] is None


def test_fader_law_is_the_square_of_the_seven_bit_level():
    assert abs(t.fader_law(0.53543305) - (68 / 127) ** 2) < 1e-9
    assert t.fader_law(1.0) == 1.0


def test_engine_class_takes_single_section_programs_without_split_or_arp():
    prog = {
        "global": {"section_enable_i": 1, "split_enabled": False},
        "synth": {"layer_a": {"enabled": True}},
    }
    assert t.engine_of(prog) == "synth"
    prog["synth"]["layer_b"] = {"enabled": True}
    assert t.engine_of(prog) is None
    prog["synth"] = {"layer_a": {"enabled": True, "arp_enabled": True}}
    assert t.engine_of(prog) is None
    assert t.engine_of({"global": {"section_enable_i": 4, "split_enabled": False}}) == "organ"
    assert t.engine_of({"global": {"section_enable_i": 4, "split_enabled": True}}) is None


def test_gap_is_dac_peak_over_native_peak_in_db():
    assert abs(t.gap_db(0.2, 0.1) - 6.0206) < 1e-3
    assert t.gap_db(0.0, 0.1) is None


def test_summary_reports_median_and_spread():
    assert t.summary([1.0, 2.0, 6.0]) == "n=3 median=+2.00 sd=2.65"
    assert t.summary([]) == "n=0"


def test_the_native_render_covers_the_same_window_as_the_lle_run_after_note_on():
    args = t.render_args(Path("ns4"), Path("p.ns4p"), Path("n.wav"))
    opt = {args[i]: args[i + 1] for i in range(len(args) - 1)}
    assert opt["--frames"] == (t.TICKS - t.ON) * 2 == t.WINDOW_FRAMES
    assert opt["--hold"] == (t.OFF - t.ON) * 2
