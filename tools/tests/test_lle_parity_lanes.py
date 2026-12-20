import lle_parity_lanes as lanes


def test_lane_ids_are_unique_and_scenarios_have_a_compare_chip():
    ids = [lane["id"] for lane in lanes.LANES]
    assert len(ids) == len(set(ids)) == 11
    assert {lane["scenario"] for lane in lanes.LANES} <= set(lanes.LANE_CHIP)


def test_every_lane_names_a_backup_entry_and_a_positive_run_length():
    for lane in lanes.LANES:
        assert lane["entry"].startswith("Program/Bank ") and lane["entry"].endswith(".ns4p")
        assert lane["ticks"] > 0 and lane["f0"] > 0


def test_route_stand_ins_are_the_four_opt_in_variables():
    assert set(lanes.ROUTE_ENV) == {
        "NS4_LLE_FIR_ACCEL",
        "NS4_LLE_CORE_ALIAS",
        "NS4_LLE_STRIP_TX",
        "NS4_LLE_FX_INSTALL",
    }
