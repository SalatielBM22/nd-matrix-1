"""Tests for tools/fx_synth_cabinet.py on synthetic words: no firmware data."""

import csv
import struct

import fx_synth_cabinet as sc


def cab(**kw):
    base = {
        "fir": [0.0] * sc.N_TAPS,
        "delay": 0,
        "gain": 1.0,
        "sections": [[1.0, 0.0, 0.0, 0.0, 0.0] for _ in range(sc.SECTIONS)],
    }
    return sc.Cabinet(**{**base, **kw})


def test_the_model_is_the_fir_plus_the_delayed_cascade():
    fir = [0.0] * sc.N_TAPS
    fir[0], fir[1] = 1.0, 0.25
    sections = [[1.0, 0.0, 0.0, 0.0, 0.0] for _ in range(sc.SECTIONS)]
    sections[3] = [2.0, 0.0, -0.5, 0.0, 0.0]
    got = sc.model(cab(fir=fir, delay=2, gain=0.5, sections=sections), [1.0, 0, 0, 0, 0])
    assert got == [1.0, 0.25, 1.0, 0.5, 0.25]


def type_rows():
    words = {sc.DELAY_CELL: (1 << 32) - 228, sc.GAIN_CELL: sc.bits(0.5)}
    words |= {sc.TAPS + k: 0 for k in range(sc.N_TAPS)}
    words[sc.TAPS + sc.N_TAPS - 1] = sc.bits(0.75)  # lag 0 is stored last
    for s in range(sc.SECTIONS):
        for i in range(5):
            words[sc.BANK + 6 * s + i] = sc.bits(float(i == 0))
    return words


def write_capture(path, words):
    fields = ["stage", "type", "dm_word", "word"]
    with path.open("w", newline="", encoding="utf-8") as fh:
        w = csv.DictWriter(fh, fieldnames=fields)
        w.writeheader()
        for kind in range(1, 7):
            delay = (1 << 32) - (242 if kind >= 5 else 228)
            for a, v in (words | {sc.DELAY_CELL: delay}).items():
                w.writerow(
                    {"stage": "type", "type": kind, "dm_word": f"{a:#x}", "word": f"{v:#010x}"}
                )


def test_dm_words_give_the_equation_parameters(tmp_path):
    path = tmp_path / "cap.csv"
    write_capture(path, type_rows())
    got = sc.cabinet_of(sc.type_words(path, 1))
    assert got.fir[:2] == [0.75, 0.0]
    assert (got.delay, got.gain) == (114, 0.5)
    assert got.sections[11] == [1.0, 0.0, 0.0, 0.0, 0.0]


def test_check_compares_the_image_words_with_the_capture(tmp_path):
    path = tmp_path / "cap.csv"
    write_capture(path, type_rows())
    code = bytearray(0x443000)
    for bank, head, _, gain in sc.ARM.values():
        for s in range(sc.SECTIONS):
            struct.pack_into("<f", code, bank + 20 * s, 1.0)
        struct.pack_into("<f", code, head, 0.75)
        struct.pack_into("<f", code, gain, 0.5)
    assert sc.check(path, bytes(code)) == []
    struct.pack_into("<f", code, sc.ARM[3][1], 0.5)
    assert sc.check(path, bytes(code)) == ["type 3: FIR differs", "type 4: FIR differs"]


def test_oracle_arguments_restart_the_accelerator_after_each_rebase():
    memory = type_rows() | {0x10: 1}
    args = sc.oracle_args(memory, [0.5] * 40, [0.0] * 40)
    pokes = [args[i + 1] for i, a in enumerate(args) if a == "--poke"]
    assert [p.split(":")[0] for p in pokes if f"{sc.CTL1:#x}=" in p] == ["1", "9"]
    assert f"1:{sc.IN_ADDR:#x}={sc.bits(0.5):#x}" in pokes
    assert not any(p.startswith("0:0x10=") for p in pokes)  # only the cabinet's words
    assert args[args.index("--calls") + 1] == "10"


def test_output_is_split_into_channels_and_compared_in_db():
    text = "call 0\n" + "".join(
        f"dump {i} {sc.bits(v):#x}\n" for i, v in enumerate([1.0, 0.0, 0.5, 0.0])
    )
    left, right = sc.parse_output(text.replace("call 0\n", ""))
    assert (left, right) == ([1.0, 0.5], [0.0, 0.0])
    assert sc.error_db([1.0, 0.501], [1.0, 0.5]) == 20 * __import__("math").log10(
        abs(0.501 - 0.5) + 1e-12
    )


def test_script_words_and_signals(tmp_path):
    script = tmp_path / "boot.script"
    script.write_text("32 0x10 0x20\n# note\n16 0x11 0x2\n", encoding="utf-8")
    assert sc.script_words(script) == {0x10: 0x20, 0x11: 0x2}
    a = sc.signals(64)
    assert a == sc.signals(64) and a["impulse"][40] == 1.0 and len(a["noise"]) == 64


def test_compare_reads_the_organ_taps_and_reports_db(tmp_path):
    source = "pub const TAPS_1: [u32; 2] = [\n    0x3f000000, 0x00000000,\n];\n"
    organ = sc.organ_taps(source)
    assert organ == {1: [0.5, 0.0]}
    committed = sc.organ_taps(sc.ORGAN_TAPS.read_text(encoding="utf-8"))
    assert sorted(committed) == [1, 3, 5] and all(len(h) == 400 for h in committed.values())
    words = type_rows() | {sc.TAPS + sc.N_TAPS - 1: 0, sc.GAIN_CELL: sc.bits(1.0)}
    path = tmp_path / "cap.csv"
    write_capture(path, words)
    lines = sc.compare(path, {1: [0.5], 3: [1.0], 5: [1.0]})
    assert lines[1].split()[:2] == ["Twin", "+6.0"]
    assert lines[2].split()[:2] == ["JC", "+0.0"]
