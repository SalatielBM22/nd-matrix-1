"""Tests for tools/fx_leslie_typed_gen.py (the typed Leslie port)."""

import ast

import fx_leslie_typed_gen as tg


def typed(text, ty=None):
    st = tg.State()
    for n, lanes in (ty or {}).items():
        st.ty[n] = list(lanes)
    t = tg.Typed(st, 1, set())
    return t, t.pair(ast.parse(text, mode="eval").body)


def test_committed_typed_files_are_not_stale():
    produced = tg.files()
    produced.pop("_parts")
    for name, text in produced.items():
        path = tg.FX_DIR / name
        assert path.read_text(encoding="utf-8") == text, f"{name} is stale: rerun the generator"


def test_lane_conversions_follow_the_register_tags():
    assert tg.as_f("x", tg.W) == "F::from_word(x)"
    assert tg.as_f("x", tg.F) == "x"
    assert tg.as_w("x", tg.F) == "x.to_word()"
    assert tg.as_v("x", tg.W) == "V::W(x)"
    assert tg.join(tg.W, tg.W) == tg.W and tg.join(tg.W, tg.F) == tg.V


def test_an_arithmetic_result_is_a_float_and_a_load_is_a_word():
    t, (a, b) = typed("fmul(r(0), r(4))", {0: (tg.F, tg.W), 4: (tg.W, tg.W)})
    assert a[1] == b[1] == tg.F
    assert "F::from_word(r4x)" in "".join(t.pre) + "".join(x[0] for x in (a, b))
    _, (c, d) = typed("ld(A(0, 3))")
    assert c[1] == d[1] == tg.W


def test_a_conditional_move_of_two_kinds_is_a_tagged_lane():
    _, (a, b) = typed("cond_ne(m, r(1), r(2))", {1: (tg.W, tg.F), 2: (tg.F, tg.F)})
    assert (a[1], b[1]) == (tg.V, tg.F)


def test_a_loop_carries_the_joined_type_of_a_lane_it_assigns():
    model = ast.parse(
        "def f(m):\n"
        "    for _ in range(wd(x[0])):\n"
        "        step(0x10, w={3: fmul(r(1), r(2))})\n"
        "        step(0x11, w={1: ld(A(0, 0))})\n"
    )
    body = model.body[0].body
    st = tg.State()
    st.ty[1] = st.ty[2] = st.ty[3] = [tg.F, tg.F]
    gen = tg.Gen(st)
    lines = gen.stmts(body, "typed_callee")
    text = "\n".join(lines)
    assert "for _ in 0..n1_loop" in text and "let mut c3x_1" in text
    assert gen.state.ty[3] == [tg.F, tg.F]
    assert gen.state.ty[1] == [tg.V, tg.V], "a float on entry, a word at the end of the body"
