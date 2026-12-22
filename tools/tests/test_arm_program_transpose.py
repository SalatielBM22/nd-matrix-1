import arm_program_transpose as apt


def test_patch_writes_bits_30_to_34_only():
    program = bytes([0xFF] * 60)
    out = apt.patch(program, 0, 0)
    assert out[:48] == program[:48]
    assert out[48 + 3] == 0xFC and out[48 + 4] == 0x1F
    assert out[48 + 5 :] == program[48 + 5 :]
    assert apt.patch(bytes(60), 1, 0b1010)[51:53] == bytes([0b11, 0b0100_0000])


def test_signed_reads_the_cell_as_two_complement():
    assert apt.signed(0xFFFFFFFA) == -6
    assert apt.signed(6) == 6
