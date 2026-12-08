#!/usr/bin/env python3
# ruff: noqa: E501
"""Generate the typed Rust port of the Leslie processor from `tools/fx_model_leslie.py`.

`tools/fx_leslie_rust_gen.py` turns every model step into a call on the tagged register machine
of `fw_leslie_core.rs` (a register is a pair of `V` words that are either a data word or a float).
This script reads the same model and emits the same steps with the register tags resolved at
generation time: a register lane is a Rust local that is a `u32` word, an `F` float or, where the
code joins two kinds, a `V`. No memory layout, no firmware bytes and no listing are read, only the
model's syntax tree. The result is `fw_leslie_typed_a.rs ..`, which `Core::call` runs when the
native path is on; the tagged port stays as the oracle (`tests_fw_leslie_native.rs` compares
every register, tag, pointer, flag and memory word after each call).

    python tools/fx_leslie_typed_gen.py            # rewrite the typed files
    python tools/fx_leslie_typed_gen.py --check    # exit 1 when a committed file is stale
"""

from __future__ import annotations

import argparse
import ast
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MODEL = ROOT / "tools" / "fx_model_leslie.py"
FX_DIR = ROOT / "crates" / "nord-core" / "src" / "fx"
CHUNK = 300  # instructions per generated file
SUFFIX = "abcdefgh"
MAX_LOOP = 64

W, F, V = "W", "F", "V"


def as_f(e: str, t: str) -> str:
    return {W: f"F::from_word({e})", F: e, V: f"Self::f({e})"}[t]


def as_w(e: str, t: str) -> str:
    return {W: e, F: f"{e}.to_word()", V: f"{e}.wd()"}[t]


def as_v(e: str, t: str) -> str:
    return {W: f"V::W({e})", F: f"V::F({e})", V: e}[t]


def join(a: str, b: str) -> str:
    return a if a == b else V


Lane = tuple[str, str]  # (rust expression, type)


class State:
    """Static type of every register lane."""

    def __init__(self) -> None:
        self.ty = [[V, V] for _ in range(16)]


class Typed:
    def __init__(self, state: State, uid: int, assigned: set[tuple[int, int]]) -> None:
        self.st = state
        self.uid = uid
        self.assigned = assigned
        self.n = 0
        self.pre: list[str] = []

    def tmp(self, e: str) -> str:
        self.n += 1
        name = f"t{self.n}_{self.uid}"
        self.pre.append(f"let {name} = {e};")
        return name

    # --- scalar (u32) expressions ---------------------------------------------------------
    def num(self, node: ast.expr) -> int:
        if isinstance(node, ast.Constant) and isinstance(node.value, int):
            return node.value
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
            return -self.num(node.operand)
        raise ValueError(f"not a constant: {ast.dump(node)}")

    def sexpr(self, node: ast.expr) -> str:
        if isinstance(node, ast.Constant) and isinstance(node.value, int):
            return f"{node.value & 0xFFFFFFFF:#x}u32"
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
            return f"{self.num(node) & 0xFFFFFFFF:#x}u32"
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
            return f"({self.sexpr(node.left)}).wrapping_add({self.sexpr(node.right)})"
        if isinstance(node, ast.Subscript) and isinstance(node.value, ast.Name):
            who = node.value.id
            if who == "mem":
                return f"m.rd({self.sexpr(node.slice)})"
            if who == "ir":
                key = node.slice.value  # type: ignore[attr-defined]
                return f"{key[0]}v[{int(key[1:])}]"
            e, t = self.lane(who, self.num(node.slice))
            return as_w(e, t)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
            fn, args = node.func.id, node.args
            if fn == "wd":
                e, t = self.laneexpr(args[0])
                return as_w(e, t)
            if fn == "A":
                return f"iv[{self.num(args[0])}].wrapping_add({self.num(args[1])}i32 as u32)"
            if fn == "I":
                return f"iv[{self.num(args[0])}]"
            if fn == "mod":
                i, mm = self.num(args[0]), self.num(args[1])
                return f"dag_next(iv[{i}], mv[{mm}], lv[{i}], bv[{i}])"
            if fn == "modi":
                i = self.num(args[0])
                return (
                    f"dag_next(iv[{i}], {self.num(args[1]) & 0xFFFFFFFF:#x}u32, lv[{i}], bv[{i}])"
                )
            if fn == "plain":
                return f"iv[{self.num(args[0])}].wrapping_add(mv[{self.num(args[1])}])"
        raise ValueError(f"unsupported scalar: {ast.dump(node)}")

    def lane(self, who: str, n: int) -> Lane:
        c = "xy".index(who)
        return (f"r{n}{who}", self.st.ty[n][c])

    def laneexpr(self, node: ast.expr) -> Lane:
        """A single lane: `x[n]` / `y[n]` or a scalar."""
        if (
            isinstance(node, ast.Subscript)
            and isinstance(node.value, ast.Name)
            and node.value.id in "xy"
        ):
            return self.lane(node.value.id, self.num(node.slice))
        return (self.sexpr(node), W)

    # --- pair expressions: two lanes, each bound to a name ------------------------------------
    def bind(self, e: Lane) -> Lane:
        return (self.tmp(e[0]), e[1])

    def pair(self, node: ast.expr) -> tuple[Lane, Lane]:
        if isinstance(node, ast.List) and len(node.elts) == 2:
            return (
                self.bind((self.sexpr(node.elts[0]), W)),
                self.bind((self.sexpr(node.elts[1]), W)),
            )
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Mult):
            assert isinstance(node.left, ast.List) and self.num(node.right) == 2
            a = self.bind((self.sexpr(node.left.elts[0]), W))
            return (a, a)
        assert isinstance(node, ast.Call) and isinstance(node.func, ast.Name), ast.dump(node)
        fn, args = node.func.id, node.args
        if fn == "r":
            n = self.num(args[0])
            return (self.lane("x", n), self.lane("y", n))
        if fn == "imm":
            a = (f"{self.num(args[0]) & 0xFFFFFFFF:#x}u32", W)
            return (a, a)
        if fn == "ld":
            t = self.tmp(f"m.ld_w({self.sexpr(args[0])})")
            return ((f"{t}[0]", W), (f"{t}[1]", W))
        if fn == "ldb":
            a = self.bind((f"m.rd({self.sexpr(args[0])})", W))
            return (a, a)
        if fn in ("cond_ne", "cond_ge", "cond_tf"):
            old, new = self.pair(args[1]), self.pair(args[2])
            out = []
            for c in range(2):
                (eo, to), (en, tn) = old[c], new[c]
                t = join(to, tn)
                eo, en = as_v(eo, to) if t == V else eo, as_v(en, tn) if t == V else en
                flag = {"cond_ne": f"az[{c}]", "cond_ge": f"an[{c}]", "cond_tf": f"tf[{c}]"}[fn]
                if fn == "cond_tf":
                    out.append(self.bind((f"if {flag} {{ {en} }} else {{ {eo} }}", t)))
                else:
                    out.append(self.bind((f"if {flag} {{ {eo} }} else {{ {en} }}", t)))
            return (out[0], out[1])
        a = [self.pair(x) for x in args]
        res: list[Lane] = []
        for c in range(2):
            x = [p[c] for p in a]
            if fn in ("fadd", "fsub", "fmul"):
                op = {"fadd": "add", "fsub": "sub", "fmul": "mul"}[fn]
                res.append((f"{as_f(*x[0])}.{op}({as_f(*x[1])})", F))
            elif fn == "fpass":
                res.append((as_f(*x[0]), F))
            elif fn == "fabs":
                res.append((f"F::from_f64({as_f(*x[0])}.to_f64().abs())", F))
            elif fn == "fclip":
                res.append(
                    (
                        f"{{ let (p, q) = ({as_f(*x[0])}.to_f64(), {as_f(*x[1])}.to_f64().abs()); F::from_f64(if p.abs() <= q {{ p }} else {{ q.copysign(p) }}) }}",
                        F,
                    )
                )
            elif fn == "ffloat":
                res.append(
                    (
                        f"F::from_f64(f64::from({as_w(*x[0])} as i32) * 2f64.powi({as_w(*x[1])} as i32))",
                        F,
                    )
                )
            elif fn == "ffix":
                res.append(
                    (
                        f"ffix_word({as_f(*x[0])}.to_f64(), {as_w(*x[1])} as i32)",
                        W,
                    )
                )
            elif fn == "ftrunc":
                res.append((f"to_int_word({as_f(*x[0])}.to_f64().trunc())", W))
            elif fn == "fext_p":
                se_node = args[3]
                if isinstance(se_node, ast.Call) and getattr(se_node.func, "id", "") == "imm":
                    signed = "true" if self.num(se_node.args[0]) != 0 else "false"
                else:
                    signed = f"{as_w(*x[3])} != 0"
                res.append(
                    (
                        f"extract({as_w(*x[0])}, {as_w(*x[1])}, {as_w(*x[2])}, {signed})",
                        W,
                    )
                )
            elif fn == "fdep_p":
                res.append((f"deposit({as_w(*x[0])}, {as_w(*x[1])}, {as_w(*x[2])})", W))
            elif fn in ("iadd", "isub", "iand"):
                op = {"iadd": "wrapping_add", "isub": "wrapping_sub"}.get(fn)
                if op:
                    res.append((f"{as_w(*x[0])}.{op}({as_w(*x[1])})", W))
                else:
                    res.append((f"{as_w(*x[0])} & {as_w(*x[1])}", W))
            elif fn == "ipass":
                res.append((as_w(*x[0]), W))
            else:
                raise ValueError(f"unsupported pair function {fn}")
        return (self.bind(res[0]), self.bind(res[1]))

    def flags(self, node: ast.expr) -> str:
        p = self.pair(node)
        an, az = [], []
        for e, t in p:
            if t == W:
                an.append(f"{e} & 0x8000_0000 != 0")
                az.append(f"{e} == 0")
            elif t == F:
                an.append(f"{e}.to_f64() < 0.0")
                az.append(f"{e}.to_f64() == 0.0")
            else:
                an.append(
                    f"match {e} {{ V::W(w) => w & 0x8000_0000 != 0, V::F(f) => f.to_f64() < 0.0 }}"
                )
                az.append(f"match {e} {{ V::W(w) => w == 0, V::F(f) => f.to_f64() == 0.0 }}")
        return f"([{an[0]}, {an[1]}], [{az[0]}, {az[1]}])"

    def comp(self, a: ast.expr, b: ast.expr) -> str:
        pa, pb = self.pair(a), self.pair(b)
        an, az = [], []
        for c in range(2):
            x, y = f"{as_f(*pa[c])}.to_f64()", f"{as_f(*pb[c])}.to_f64()"
            an.append(f"{x} < {y}")
            az.append(f"{x} == {y}")
        return f"([{an[0]}, {an[1]}], [{az[0]}, {az[1]}])"

    # --- steps --------------------------------------------------------------------------------
    def dict_items(self, node: ast.expr):
        assert isinstance(node, ast.Dict)
        for k, v in zip(node.keys, node.values, strict=True):
            assert k is not None
            yield (k.value if isinstance(k, ast.Constant) and isinstance(k.value, str) else self.num(k)), v  # fmt: skip

    def step(self, call: ast.Call) -> str:
        pc = self.num(call.args[0])
        u = self.uid
        kw = {k.arg: k.value for k in call.keywords}
        post: list[str] = []
        newty: list[tuple[int, int, str]] = []
        for n, v in self.dict_items(kw["w"]) if "w" in kw else ():
            p = self.pair(v)
            self.pre.append(f"let w{n}x_{u} = {p[0][0]}; let w{n}y_{u} = {p[1][0]};")
            post.append(f"let r{n}x = w{n}x_{u}; let r{n}y = w{n}y_{u};")
            newty += [(n, 0, p[0][1]), (n, 1, p[1][1])]
        for key, lane in (("wx", 0), ("wy", 1)):
            for n, v in self.dict_items(kw[key]) if key in kw else ():
                e, t = self.laneexpr(v)
                self.pre.append(f"let {key}{n}_{u} = {e};")
                post.append(f"let r{n}{'xy'[lane]} = {key}{n}_{u};")
                newty.append((n, lane, t))
        for k, tup in enumerate(kw["st"].elts if "st" in kw else []):
            assert isinstance(tup, ast.Tuple)
            sa = self.sexpr(tup.elts[0])
            p = self.pair(tup.elts[1])
            self.pre.append(f"let (sa{k}_{u}, sv{k}_{u}) = ({sa}, [{as_w(*p[0])}, {as_w(*p[1])}]);")
            post.append(f"m.wr2_w(sa{k}_{u}, sv{k}_{u});")
        for key, v in self.dict_items(kw["d"]) if "d" in kw else ():
            kind, n = key[0], int(key[1:])
            self.pre.append(f"let d_{key}_{u} = {self.sexpr(v)};")
            post.append(f"{kind}v[{n}] = d_{key}_{u};")
            if kind == "b":
                post.append(f"iv[{n}] = d_{key}_{u};")
        if "fl" in kw:
            call_fl = kw["fl"]
            assert isinstance(call_fl, ast.Call) and isinstance(call_fl.func, ast.Name)
            if call_fl.func.id == "comp":
                self.pre.append(f"let fl_{u} = {self.comp(call_fl.args[0], call_fl.args[1])};")
            else:
                self.pre.append(f"let fl_{u} = {self.flags(call_fl.args[-1])};")
            post.append(f"an = fl_{u}.0; az = fl_{u}.1;")
        if "tf" in kw:
            post.append("tf = [false; 2];")
        for n, c, t in newty:
            self.st.ty[n][c] = t
            self.assigned.add((n, c))
        return f"{' '.join(self.pre + post)} m.tick({pc:#x});"


def lane_decls(state: State) -> list[str]:
    """Load every register lane from the machine with the static type."""
    out = []
    for n in range(16):
        for c, w in enumerate("xy"):
            t = state.ty[n][c]
            src = f"m.rg[{n}][{c}]"
            e = {W: f"{src}.wd()", F: f"Self::f({src})", V: src}[t]
            out.append(f"let r{n}{w} = {e};")
    return out


def lane_stores(state: State) -> list[str]:
    out = []
    for n in range(16):
        e = [as_v(f"r{n}{w}", state.ty[n][c]) for c, w in enumerate("xy")]
        out.append(f"m.rg[{n}] = [{e[0]}, {e[1]}];")
    return out


MACHINE_LOAD = [
    "let (mut iv, mut mv, mut lv, mut bv) = (m.i, m.m, m.l, m.b);",
    "let (mut an, mut az, mut tf) = (m.an, m.az, m.tf);",
]
MACHINE_STORE = [
    "m.i = iv; m.m = mv; m.l = lv; m.b = bv;",
    "m.an = an; m.az = az; m.tf = tf;",
]


class Gen:
    """Walks model statements, emitting typed lines and tracking the lane types."""

    def __init__(self, state: State) -> None:
        self.state = state
        self.uid = 0
        self.assigned: set[tuple[int, int]] = set()

    def stmts(self, body: list[ast.stmt], callee: str) -> list[str]:
        out: list[str] = []
        for s in body:
            if isinstance(s, ast.For):
                out += self.loop(s, callee)
                continue
            if not isinstance(s, ast.Expr):
                continue  # the `ops(m)` unpacking at the top of the model function
            assert isinstance(s.value, ast.Call)
            fn = s.value.func
            if isinstance(fn, ast.Name) and fn.id == "step":
                self.uid += 1
                out.append(Typed(self.state, self.uid, self.assigned).step(s.value))
            elif isinstance(fn, ast.Attribute) and fn.attr == "call":
                # flush the registers, run the typed callee, reload every lane as a tagged value
                out += lane_stores(self.state) + MACHINE_STORE
                out.append(f"m.{callee}();")
                self.state.ty = [[V, V] for _ in range(16)]
                out.append(
                    "iv = m.i; mv = m.m; lv = m.l; bv = m.b; an = m.an; az = m.az; tf = m.tf;"
                )
                out += [
                    f"let r{n}{w} = m.rg[{n}][{c}];" for n in range(16) for c, w in enumerate("xy")
                ]
            else:
                raise ValueError(ast.dump(s))
        return out

    def loop(self, node: ast.For, callee: str) -> list[str]:
        typer = Typed(self.state, self.uid, self.assigned)
        count = typer.sexpr(node.iter.args[0])  # type: ignore[attr-defined]
        s0 = [list(t) for t in self.state.ty]
        # fixed point of the lane types over the body (types only move towards V)
        entry = [list(t) for t in s0]
        while True:
            probe = Gen(State())
            probe.state.ty = [list(t) for t in entry]
            probe.uid = self.uid
            probe.stmts(node.body, callee)
            nxt = [[join(entry[n][c], probe.state.ty[n][c]) for c in range(2)] for n in range(16)]
            if nxt == entry:
                break
            entry = nxt
        carried = sorted(
            (n, c) for n in range(16) for c in range(2) if entry[n][c] != s0[n][c] or True
        )
        # lanes the body assigns (found by a probe at the fixed point)
        probe = Gen(State())
        probe.state.ty = [list(t) for t in entry]
        probe.uid = self.uid
        probe.stmts(node.body, callee)
        carried = sorted(probe.assigned)
        lines = [f"let n{self.uid + 1}_loop = ({count}).min({MAX_LOOP});"]
        loop_id = self.uid + 1
        for n, c in carried:
            w = "xy"[c]
            lines.append(
                f"let mut c{n}{w}_{loop_id} = {as_v(f'r{n}{w}', s0[n][c]) if entry[n][c] == V else f'r{n}{w}'};"
            )
        self.state.ty = [list(t) for t in entry]
        lines.append(f"for _ in 0..n{loop_id}_loop {{")
        for n, c in carried:
            w = "xy"[c]
            lines.append(f"    let r{n}{w} = c{n}{w}_{loop_id};")
        body = self.stmts(node.body, callee)
        lines += [f"    {ln}" for ln in body]
        for n, c in carried:
            w = "xy"[c]
            end = self.state.ty[n][c]
            e = as_v(f"r{n}{w}", end) if entry[n][c] == V else f"r{n}{w}"
            lines.append(f"    c{n}{w}_{loop_id} = {e};")
        lines.append("}")
        self.state.ty = [list(t) for t in entry]
        for n, c in carried:
            w = "xy"[c]
            lines.append(f"let r{n}{w} = c{n}{w}_{loop_id};")
        self.assigned |= set(carried)
        return lines


def header(doc: str) -> list[str]:
    return [
        f"//! {doc}",
        "//!",
        "//! GENERATED by `python tools/fx_leslie_typed_gen.py` from `tools/fx_model_leslie.py`; do not",
        "//! edit. The same steps as `fw_leslie_main_*.rs` with the register tags resolved at generation",
        "//! time. VERIFIED: equal state to the tagged port after every call (`tests_fw_leslie_native.rs`).",
        "",
        "#![allow(unused_imports)]",
        "use super::fw_ext40::Fp;",
        "use super::fw_leslie_core::{dag_next, Core, V};",
        "use super::fw_leslie_ops::{deposit, extract, ffix_word, to_int_word};",
        "",
        "#[allow(",
        "    clippy::too_many_lines,",
        "    clippy::let_and_return,",
        "    clippy::unreadable_literal,",
        "    clippy::cast_possible_wrap,",
        "    unused_assignments,",
        "    unused_mut,",
        "    unused_variables",
        ")]",
        "impl<F: Fp> Core<F> {",
    ]


def emit_fn(name: str, doc: str, gen: Gen, body: list[str], entry: State, part: str) -> str:
    return "\n".join(
        [
            *header(doc),
            "    #[rustfmt::skip]",
            f"    pub(super) fn {name}(&mut self) {{",
            "        let m = self;",
            *[f"        {ln}" for ln in MACHINE_LOAD],
            *[f"        {ln}" for ln in lane_decls(entry)],
            *[f"        {ln}" for ln in body],
            *[f"        {ln}" for ln in lane_stores(gen.state)],
            *[f"        {ln}" for ln in MACHINE_STORE],
            "    }",
            "}",
            "",
        ]
    )


def files() -> dict[str, str]:
    tree = ast.parse(MODEL.read_text(encoding="utf-8"))
    fns = {n.name: n.body for n in tree.body if isinstance(n, ast.FunctionDef)}
    main = [s for s in fns["main"] if isinstance(s, ast.Expr)]
    chunks: list[list[ast.stmt]] = [[]]
    count = 0
    for s in main:
        chunks[-1].append(s)
        if isinstance(s.value, ast.Call) and getattr(s.value.func, "id", "") == "step":  # type: ignore[attr-defined]
            count += 1
            if count % CHUNK == 0:
                chunks.append([])
    out: dict[str, str] = {}
    state = State()
    uid = 0
    for k, chunk in enumerate(chunks):
        gen = Gen(state)
        gen.uid = uid
        entry = State()
        entry.ty = [list(t) for t in state.ty]
        body = gen.stmts(chunk, "typed_callee")
        uid = gen.uid
        state = gen.state
        out[f"fw_leslie_typed_{SUFFIX[k]}.rs"] = emit_fn(
            f"typed_{SUFFIX[k]}",
            f"The Leslie processor `0x1256AD..0x126366`, typed, part {k + 1} of {len(chunks)}.",
            gen,
            body,
            entry,
            SUFFIX[k],
        )
    gen = Gen(State())
    entry = State()
    body = gen.stmts(fns["callee"], "typed_callee")
    out["fw_leslie_typed_callee.rs"] = emit_fn(
        "typed_callee", "The Leslie cabinet routine `0x1237F8`, typed.", gen, body, entry, "callee"
    )
    out["_parts"] = str(len(chunks))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ns = ap.parse_args(argv)
    produced = files()
    parts = int(produced.pop("_parts"))
    stale = []
    for name, text in produced.items():
        path = FX_DIR / name
        if ns.check:
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                stale.append(name)
        else:
            path.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(produced)} files, {parts} parts")
    if stale:
        print("stale:", ", ".join(stale))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
