import json

import arm_piano_dyncomp as dc


def test_differences_ignore_order_and_count_repeats():
    only_a, only_b = dc.differences([(1,), (2,), (2,)], [(2,), (1,), (3,)])
    assert dict(only_a) == {(2,): 1}
    assert dict(only_b) == {(3,): 1}


def test_logs_command_compares_two_boot_logs(tmp_path, capsys):
    row = {"chip": "FX", "core": 0, "w1": "0x1", "w2": "0x2"}
    first, second = tmp_path / "a.jsonl", tmp_path / "b.jsonl"
    first.write_text(json.dumps(row) + "\n")
    second.write_text(json.dumps({**row, "w2": "0x3"}) + "\n")
    assert dc.main(["logs", str(first), str(second)]) == 0
    out = json.loads(capsys.readouterr().out)
    assert out["messages"] == [1, 1]
    assert out["differing"] == 1
    assert out["only_second"] == [["FX", 0, "0x1", "0x3"]]


def test_messages_only_in_the_second_capture_count_as_differing():
    assert dc.summary("extra", [(1,)], [(1,), (2,)])["differing"] == 1
    assert dc.summary("swap", [(1,), (2,)], [(1,), (3,)])["differing"] == 1
