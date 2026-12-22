import arm_b3_wheel_law as law

N = law.SLOTS


def matrix(entries: dict[tuple[int, int], int]) -> bytes:
    out = bytearray(N * N)
    for (src, dst), v in entries.items():
        out[src * N + dst] = v
    return bytes(out)


def main_weights(slots: dict[int, int]) -> list[int]:
    return [slots.get(i, 0) for i in range(N)]


def test_clean_adds_nothing():
    assert law.leak(matrix({(1, 2): 255}), main_weights({1: 1 << 20}), 0) == [0] * N


def test_vintage_shift_and_reach():
    m = matrix({(24, 30): 64, (10, 60): 128})
    w = main_weights({24: 1 << 20, 10: 1 << 20})
    v1, v2 = law.leak(m, w, 1), law.leak(m, w, 2)
    assert v1[30] == 64 << 6 and v1[60] == 0
    assert v2[30] == 64 << 8 and v2[60] == 128 << 8


def test_integer_law_truncates_and_float_law_does_not():
    m = matrix({(0, 1): 3})
    w = main_weights({0: 100})
    assert law.leak(m, w, 2)[1] == 0
    assert law.float_leak(m, w, 2)[1] == 300 / 4096
    assert law.float_leak(m, w, 0)[1] == 0.0


def test_locate_rejects_a_foreign_image(tmp_path, capsys):
    path = tmp_path / "code.bin"
    path.write_bytes(bytes(0x300000))
    assert law.main(["locate", str(path)]) == 0
    assert "not found" in capsys.readouterr().out


def test_db_of_zero():
    assert law.db(0) == float("-inf") and law.db(1.0) == 0.0
