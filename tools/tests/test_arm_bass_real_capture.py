import arm_bass_real_capture as cap
import pytest

B = cap.f32_bits
# one note-on: two partials in window 1, two on the same word of window 2, both gain words
STREAM = [
    (0x95116, B(0.5)),
    (0x951FD, B(0.25)),
    (0x95122, B(0.75)),
    (0x95209, B(0.125)),
    (0xB44C9, B(0.09375)),
    (0x95122, B(0.625)),
    (0x9524D, B(0.5)),
    (0x9512E, B(0.375)),
    (0x9524D, B(0.75)),
    (0xB44CB, B(0.1875)),
    (0x954E6, B(1.0)),
]


def test_partials_pair_each_window_word_with_the_generator_word_before_it():
    found, gains = cap.partials(STREAM)
    assert found == [
        cap.Partial(24, 0.5, 1, 12, 0.25),
        cap.Partial(36, 0.75, 1, 24, 0.125),
        cap.Partial(36, 0.625, 2, 12, 0.5),
        # the word is accumulated: the second partial adds 0.25
        cap.Partial(48, 0.375, 2, 12, 0.25),
    ]
    assert gains == {0xB44C9: 0.09375, 0xB44CB: 0.1875}
    assert cap.windows(STREAM) == {0x951FD: 0.25, 0x95209: 0.125, 0x9524D: 0.75}


def test_a_window_word_without_a_generator_word_is_an_error():
    with pytest.raises(ValueError, match="without a generator"):
        cap.partials([(0x951FD, B(0.25))])


def test_window_of_splits_the_two_windows():
    assert cap.window_of(0x951F1) == (1, 0)
    assert cap.window_of(0x95240) == (1, 79)
    assert cap.window_of(0x95241) == (2, 0)
    assert cap.window_of(0x951F0) is None and cap.window_of(0xB44C9) is None


def test_shape_is_relative_to_the_key():
    found, _ = cap.partials(STREAM)
    assert cap.shape(found, 36) == [(1, -12, 0), (1, 0, 12), (2, 0, 0), (2, 12, 0)]


def test_level_parts_split_the_two_drawbars_and_reject_a_cross_term():
    table = {(a, b): [3 + 10 * a, a * a + 2 * b] for a in (0, 1, 2) for b in (0, 1, 2)}
    assert cap.level_parts(table) == [
        (3, [0, 10, 20], [0, 0, 0]),
        (0, [0, 1, 4], [0, 2, 4]),
    ]
    table[2, 2] = [23, 9]
    with pytest.raises(ValueError, match="entry 1 at"):
        cap.level_parts(table)


def test_linearity_error_compares_weights_per_level_unit():
    one = [cap.Partial(36, 1.0, 1, 0, 0.5), cap.Partial(36, 1.0, 1, 1, 0.0)]
    half = [cap.Partial(36, 1.0, 1, 0, 0.25), cap.Partial(36, 1.0, 1, 1, 9.0)]
    # the second entry has no level, so a weight there breaks the model
    assert cap.linearity_error(one, [100, 0], half, [50, 0]) == float("inf")
    silent = [half[0], cap.Partial(36, 1.0, 1, 1, 0.0)]
    assert cap.linearity_error(one, [100, 0], silent, [50, 0]) == 0.0
    assert cap.linearity_error(one, [100, 0], silent, [100, 0]) == pytest.approx(0.0025)


def test_sum_error_counts_words_off_the_sum_of_the_keys():
    singles = [{1: 0.5, 2: 0.25}, {1: 0.25}]
    assert cap.sum_error({1: 0.75, 2: 0.25}, singles) == (0, 0.0)
    count, worst = cap.sum_error({1: 0.75, 2: 0.25, 3: 0.125, 4: 1e-7}, singles)
    assert (count, worst) == (1, 0.125)
    assert cap.sum_error({1: 0.75}, singles) == (1, 0.25)


def test_csv_lines_list_partials_and_level_parts():
    found, gains = cap.partials(STREAM)
    lines = cap.key_lines({36: (found, gains)})
    assert lines[0] == "key,entry,wheel,wheel_weight_bits,window,index,weight_bits"
    assert lines[1] == "36,0,24,0x3f000000,1,12,0x3e800000"
    assert len(lines) == 5
    assert cap.level_lines([(3, [0, 1], [0, 2])]) == [
        "entry,drawbar,position,level",
        "0,base,0,3",
        "0,16,0,0",
        "0,16,1,1",
        "0,8,0,0",
        "0,8,1,2",
    ]


def test_the_parser_takes_the_two_outputs():
    a = cap.build_parser().parse_args(["c", "s", "k", "--keys", "a.csv", "--levels", "b.csv"])
    assert (a.keys.name, a.levels.name) == ("a.csv", "b.csv")
