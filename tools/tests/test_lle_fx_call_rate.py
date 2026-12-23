import lle_fx_call_rate as cr
import pytest

SPEED = 0x68220


def report(phase, frames, speed=SPEED):
    """The two probe lines and the host line of an `lle_engine_run` report."""
    return (
        f"probe fx1:0xc1168+3: peak 1.0, last [{speed:08x} {speed:08x} {phase:08x}]\n"
        "probe fx1:0xc1195+1: peak 1.0, last [00000001]\n"
        f"host: {frames} frames, nonzero 3, peak 0.1, rms 0.01\n"
    )


def test_the_probes_cover_the_speed_phase_and_block_words():
    assert cr.probes() == ["--probe", "fx1:0xc1168:3", "--probe", "fx1:0xc1195:1"]


def test_half_the_frames_are_handled_when_a_call_comes_every_fourth():
    first = cr.parse(report(0xFFFF_0000, 25_320))
    second = cr.parse(report((0xFFFF_0000 + 18 * SPEED) % 2**32, 25_392))
    out = cr.call_rate(first, second)
    assert out["calls"] == 18
    assert out["frames_per_call"] == 4.0
    assert out["handled_per_call"] == 2
    assert out["share"] == 0.5


def test_a_ramping_or_stopped_rotor_is_refused():
    first = cr.parse(report(0, 100))
    with pytest.raises(ValueError, match="ramping"):
        cr.call_rate(first, cr.parse(report(0, 200, speed=SPEED + 1)))
    with pytest.raises(ValueError, match="did not move"):
        cr.call_rate(first, cr.parse(report(0, 200)))


def test_a_report_without_probes_is_refused():
    with pytest.raises(ValueError, match="lacks"):
        cr.parse("host: 5 frames")
