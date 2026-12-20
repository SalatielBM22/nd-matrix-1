import lle_parity_fx as fx

CSV = """family,case,port,engine_null_db,parity_null_db
comp,a,compressor,-12.4,-326.0
comp,b,compressor,-4.1,-47.7
"""


def test_the_worst_default_case_and_ranges_are_reported_per_family():
    out = fx.fx_null_summary(CSV)["comp"]
    assert out["cases"] == 2
    assert out["engine_db"] == [-12.4, -4.1] and out["parity_db"] == [-326.0, -47.7]
    assert out["worst_parity_case"] == "b"
