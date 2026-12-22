"""Circular-buffer bounds of the DAG on the ADI simulators against the model (D1110).

usage: python dag_probe.py fx_core2_sram.bin probe.dxe fixture.txt --work DIR --census-run PATH
       [--target 21571|21489] [--edges] [--seed N]

400 cases of `R0 = DM(I2, M4)` (post-modify) and `I2 = MODIFY(I2, M5)` with `CBUFEN` set, random
large bases, lengths and steps (`--edges`: steps that land on and next to every bound instead);
only the resulting `I2` is compared. The two instruction words are
read from the image at run time. Prints how many cases the model and each candidate rule match.
"""
import argparse
import collections
import os
import random
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))
import census_diff as cd  # noqa: E402

M32 = 0xFFFFFFFF
RULES = ('unsigned', 'signed', 'diff', 'exact', 'wide')
CORNERS = (0, 0xB2000, 0x7FFFF000, 0x80000000, 0xC00B0000, 0xFFFFF000)
FORMS = {'post': (0x120DE8, 1, 'm4'), 'modify': (0x120DB0, 2, 'm5')}
MODE1 = 0x01000000   # CBUFEN


def s32(v):
    return v - (1 << 32) if v & 0x80000000 else v


def rule(kind, i, m, length, base):
    """Index after a step of `m` from `i` in the buffer `(base, length)` under the named rule:
    `unsigned` and `signed` compare the stepped word with `B` / `B + L`, `diff` takes the sign of
    the 32-bit difference, `exact` compares without overflow."""
    n = (i + m) & M32
    if kind == 'wide':
        return wide(i, m, length, base)
    top = (base + length) & M32
    if kind == 'unsigned':
        over, under = n >= top, n < base
    elif kind == 'signed':
        over, under = s32(n) >= s32(top), s32(n) < s32(base)
    elif kind == 'diff':
        over, under = s32((n - top) & M32) >= 0, s32((n - base) & M32) < 0
    else:
        over, under = i + s32(m) >= base + length, i + s32(m) < base
    if s32(m) >= 0:
        return (n - length) & M32 if over else n
    return (n + length) & M32 if under else n


def wide(i, m, length, base):
    """The ADSP-21489 rule: `B + L` does not wrap at 32 bits. A negative step takes the true
    (negative or not) sum below `B` plus `L`, and a result still below zero reads `0xFFFFFFFF`."""
    n = (i + m) & M32
    if not length:
        return n
    if s32(m) >= 0:
        return (n - length) & M32 if n >= base + length else n
    true = i + s32(m)
    if true >= base:
        return n
    return M32 if true + length < 0 else (true + length) & M32


def edge_cases(seed=11):
    """`MODIFY` cases whose sum lands on, just below and just above every bound."""
    rnd = random.Random(seed)
    out = []
    for base in CORNERS + (0x100, 0x7FFFFFF0, 0xFFFFFFF0, 0x40000000):
        for length in (0, 1, 0x10, 0x5000, 0x40000000, 0x80000000, 0xC0000000):
            top = base + length
            marks = (0, base, top, -length, 1 << 32, (1 << 32) + top, 1 << 31)
            for v in (mark + d for mark in marks for d in (-1, 0, 1)):
                i = rnd.choice([base, base + max(length - 1, 0), 0, 5, 0x7FFFFFFF, 0x80000000,
                                M32, rnd.getrandbits(32)]) & M32
                m = v - i
                if -(1 << 31) <= m < 1 << 31:
                    out.append(('modify', i, m & M32, length, base))
    rnd.shuffle(out)
    return out[:600]


def cases(count=400, seed=5):
    """`(form, i, m, length, base)`; the post-modify form loads `DM(I2)`, so its index stays in
    real memory or the case becomes a `MODIFY`."""
    rnd = random.Random(seed)
    out = []
    for n in range(count):
        form = 'post' if n % 2 == 0 else 'modify'
        length = rnd.choice([0x10, 0x5000, 0x40000000, 0x80000, 1])
        base = rnd.choice(CORNERS)
        i = (base + rnd.randrange(0, length)) & M32
        if form == 'modify' and rnd.random() < 0.5:
            i = rnd.choice(CORNERS) + rnd.randrange(0, 0x1000) & M32
        small = rnd.choice([1, -1, 0x10, -0x10, 0x5100, -0x5100])
        large = rnd.choice(CORNERS + (0x40000000, 0x3FFFF470, 0x80000010)) + rnd.randrange(-64, 64)
        m = rnd.choice([small, large]) & M32
        if form == 'post':
            i = 0xB4800 if n % 4 == 0 else i
            if i != 0xB4800 and not 0xB0000 <= i < 0xB8000:
                form = 'modify'
        out.append((form, i, m, length, base))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('image')
    ap.add_argument('dxe')
    ap.add_argument('fixture')
    ap.add_argument('--work', required=True)
    ap.add_argument('--census-run', required=True)
    ap.add_argument('--target', choices=['21489', '21571'], default='21571')
    ap.add_argument('--edges', action='store_true')
    ap.add_argument('--seed', type=int)
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    names = cd.layout()
    img = open(a.image, 'rb').read()
    parcels = {f: ''.join('%04X' % p for p in struct.unpack('<%dH' % n, img[at * 2:(at + n) * 2]))
               for f, (at, n, _) in FORMS.items()}
    syms = {row.split()[1]: int(row.split()[2], 16) for row in open(a.fixture) if row.startswith('sym ')}
    rnd = random.Random(5)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    seed = {} if a.seed is None else {'seed': a.seed}
    made, lines = (edge_cases if a.edges else cases)(**seed), []
    for form, i, m, length, base in made:
        st = cd.make_state(rnd, syms['_scr'], MODE1)
        for k, v in (('mode1', MODE1), ('i2', i), ('b2', base), ('l2', length), (FORMS[form][2], m)):
            st[names.index(k)] = v
        word = parcels[form]
        lines.append(word + '0001' * (10 - len(word) // 4) + ' ' + ' '.join('%08X' % w for w in st))
    path = os.path.join(a.work, 'dag.txt')
    head = ('plus\n' if a.target == '21571' else '') + 'scr ' + ' '.join('%08X' % w for w in scr)
    open(path, 'w').write('\n'.join([head] + lines) + '\n')
    model = subprocess.check_output([os.path.abspath(a.census_run), a.fixture, path],
                                    universal_newlines=True)
    out = path + '.sim'
    if os.path.exists(out):
        os.remove(out)
    batch = [sys.executable, os.path.join(HERE, 'sim_batch.py'), a.dxe, path, '--output', out]
    subprocess.check_call(batch + ['--target', a.target, '--case-timeout', '100000'])
    k = names.index('i2')
    score, total = collections.Counter(), 0
    sim = open(out).read().split('\n')
    for (_, i, m, length, base), s, r in zip(made, sim, model.split('\n')):
        if not s or s.startswith(('HALT', 'FAULT')):
            continue
        total += 1
        got = int(s.split()[k], 16)
        score['model'] += int(r.split()[k], 16) == got
        for kind in RULES:
            score[kind] += rule(kind, i, m, length, base) == got
    print(total, 'cases', dict(score))


if __name__ == '__main__':
    main()
