import lle_arp_census as arp


def test_only_silent_arpeggiator_rows_are_selected_and_carry_the_probe_column(tmp_path):
    census = tmp_path / "c.csv"
    census.write_text(
        "name,arp,status,engine_run_peak\nA,1,silent,0\nB,0,silent,0\nC,1,compared,0\n"
    )
    assert [(r["name"], r["probe_peak"]) for r in arp.arp_silent(census)] == [("A", "0")]


def test_call_counts_and_pass_time_are_read_from_the_engine_report():
    report = "ran 12000 ticks (0.500 s virtual)\npasses 6000, ARM messages 3\n" + "".join(
        f"arm-count {a:#010x}: {i} calls, last r0..r3\n"
        for i, a in enumerate(arp.ARM_FUNCS.values())
    )
    assert arp.call_counts(report) == {"updater": 0, "player": 1, "listener": 2, "key_handler": 3}
    assert arp.pass_ms(report) == 12000 / 6000 / 24000 * 1000.0


def test_note_ons_are_the_key_words_with_both_on_bits_after_the_boot():
    msgs = (
        "--msg 10:0xc1dcc=0x300e200\n"  # boot recall, before the key
        "--msg 2000:0xc1dcc=0x300e200\n"  # on
        "--msg 2500:0xc1dcc=0xe200\n"  # off
        "--msg 3000:0xc1dcd=0x23f4e200\n"  # on
        "--msg 3500:0xc1dcd=0x20f4e200\n"  # off
        "--msg 4000:0xb0000=0x300e200\n"  # not a key word
    )
    assert arp.note_on_ms(msgs, 0.5) == [1000.0, 1500.0]


def test_the_step_is_the_smallest_gap_between_distinct_onsets():
    assert arp.step_ms([250.0, 125.0, 126.0, 625.0]) == 124.0
    assert arp.step_ms([10.0, 11.0]) is None
    assert arp.step_ms([]) is None


def test_the_native_step_ignores_layers_without_an_arpeggiator():
    def layer(mode, *ms):
        return {
            "arp_mode": mode,
            "master_bpm": 120.0,
            "events": [{"on": True, "ms": t} for t in ms] + [{"on": False, "ms": 1.0}],
        }

    doc = {"layers": [layer("Off", 0.0), layer("Up", 250.0, 500.0), layer("Poly", 500.0)]}
    assert arp.native_arp(doc) == (120.0, 250.0)


def test_the_image_dir_boots_the_program_eeprom_and_links_the_chips(tmp_path):
    images = tmp_path / "img"
    (images / "arm").mkdir(parents=True)
    for s in arp.SHARED:
        (images / s).mkdir()
    for f in ("arm/bank0_CODE.bin", "arm/bank0_SRAM.bin", "boot_log.jsonl"):
        (images / f).write_text(f)
    (tmp_path / "ee").write_text("program")
    out = arp.image_dir(tmp_path / "w", images, tmp_path / "ee")
    assert (out / "arm" / "eeprom.bin").read_text() == "program"
    assert all((out / s).is_symlink() for s in arp.SHARED)


def test_a_cluster_of_onsets_counts_at_its_latest_member():
    assert arp.step_ms([0.0, 2.0, 100.0]) == 98.0


def test_key_on_notes_are_dropped_only_when_a_layer_without_arp_sounds():
    times = [62.5, 127.0, 254.0]
    assert arp.arp_onsets(times, False) == times
    assert arp.arp_onsets(times, True) == [127.0, 254.0]
    off = {"arp_mode": "Off", "events": [{"on": True, "ms": 0.0}]}
    up = {"arp_mode": "Up", "events": []}
    assert arp.has_unarped_layer({"layers": [off, up]})
    assert not arp.has_unarped_layer({"layers": [up, {**off, "events": []}]})
