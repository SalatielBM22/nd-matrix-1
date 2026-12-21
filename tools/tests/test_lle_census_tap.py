import os

import lle_census_shape as shape
import lle_census_tap as tap


def test_an_older_backup_with_the_same_name_size_and_mtime_is_not_current(tmp_path):
    ns4, bk, out = tmp_path / "ns4", tmp_path / "bank.ns4b", tmp_path / "n.wav"
    ns4.write_text("x")
    bk.write_bytes(b"A" * 100)
    out.write_text("w")
    out.with_suffix(".src").write_text(tap.native_stamp([ns4, bk]))
    assert tap.native_current(out, [ns4, bk])
    st = bk.stat()
    bk.write_bytes(b"B" * 100)
    os.utime(bk, ns=(st.st_atime_ns, st.st_mtime_ns))
    assert bk.stat().st_size == st.st_size and bk.stat().st_mtime_ns == st.st_mtime_ns
    assert not tap.native_current(out, [ns4, bk])


def test_the_edge_hash_sees_the_tail_of_a_large_file_but_not_its_middle(tmp_path):
    f = tmp_path / "big"
    n = 3 * tap.STAMP_EDGE
    base = bytearray(n)
    f.write_bytes(bytes(base))
    h0 = tap.edge_hash(f)
    base[n // 2] = 1
    f.write_bytes(bytes(base))
    assert tap.edge_hash(f) == h0, "the middle is not hashed (cheap by design)"
    base[-1] = 1
    f.write_bytes(bytes(base))
    assert tap.edge_hash(f) != h0


def test_tap_plan_lane_chip_and_cause():
    assert tap.plan("synth", tap=True) == [("pno-key", "plain"), ("pno-key", "tap")]
    assert tap.plan("piano", tap_only=True) == []
    assert tap.lane_chip({"scenario": "pno-key", "chip": tap.TAP_CHIP}) == "pno2"
    quiet = {"lle_host_audible": False, "lle_lane_audible": False}
    assert tap.tap_cause(quiet).startswith("silent even with the synth tap")
    assert "unity gain" in tap.tap_cause({"lle_host_audible": True, "lle_lane_audible": True})


def test_shape_helpers_decay_and_worst_band():
    rep = {"release": {"core": {"blocks_db": [0, -10]}, "lle": {"blocks_db": [0, 0]}}}
    assert shape.decay_delta_db(rep) == -10.0
    assert shape.decay_delta_db({}) is None
    bands = {"low": {"core": -90.0, "lle": -85.0}, "mid": {"core": -20.0, "lle": -10.0}}
    assert shape.worst_band({"bands_db": bands}) == ("mid", 10.0)
