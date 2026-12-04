"""Steady-state per-instruction cost probe (EMUCLK deltas), ADSP-21489 and ADSP-21571 (`--plus`).

usage: python gen_cost_probe.py <outdir> [--plus]  -> <outdir>/cost.asm, cost.c, cost.json
Bean ns4-f8ya. `gen_cycle_probe.py` measures one-off sequences; the libdsp kernels spend their time
in hardware loops, so this probe measures the cost per iteration of a loop body (instruction class
in the body) in steady state. Each body runs in `lcntr = N` loops with N = 8 and N = 40; the cost
per iteration is (c40 - c8) / 32 and the fixed set-up cost is c8 - 8 * per-iteration. The whole
case list is one subroutine called twice (pass 1 cold, pass 2 warm). Stored word = cycles + 1 (the
second `EMUCLK` read). Own source, no vendor code.
"""
import json
import os
import sys

# (name, body lines); the last line is the loop-end instruction. `%d` = unique number.
BODIES = [
    ('nop', ['nop;']),
    ('nop x2', ['nop;', 'nop;']),
    ('nop x4', ['nop;'] * 4),
    ('alu', ['r1 = r2 + r3;']),
    ('alu x4', ['r1 = r2 + r3;', 'r4 = r5 + r6;', 'r7 = r8 + r9;', 'r13 = r14 + r15;']),
    ('dm read', ['r1 = dm(i0, m0);']),
    ('dm read x4', ['r1 = dm(i0, m0);'] * 4),
    ('pm read', ['r1 = pm(i8, m8);']),
    ('pm read x4', ['r1 = pm(i8, m8);'] * 4),
    ('pm read + 3 alu', ['r1 = pm(i8, m8);', 'r4 = r5 + r6;', 'r7 = r8 + r9;', 'r13 = r14 + r15;']),
    ('pm write', ['pm(i8, m8) = r1;']),
    ('dm write', ['dm(i0, m0) = r1;']),
    ('dual read', ['r1 = dm(i0, m0), r2 = pm(i8, m8);']),
    ('dual read x4', ['r1 = dm(i0, m0), r2 = pm(i8, m8);'] * 4),
    ('dual read + alu', ['r3 = r8 + r12, r1 = dm(i0, m0), r2 = pm(i8, m8);']),
    ('dual read + alu x4', ['r3 = r8 + r12, r1 = dm(i0, m0), r2 = pm(i8, m8);'] * 4),
    ('dm write + pm read', ['dm(i0, m0) = r1, r2 = pm(i8, m8);']),
    ('dual read + fmul + fadd', ['f3 = f0 * f4, f6 = f8 + f12, f1 = dm(i0, m0), f2 = pm(i8, m8);']),
    ('fmul + fadd', ['f3 = f0 * f4, f6 = f8 + f12;']),
    ('nop + cond alu', ['nop;', 'if eq r1 = r2 + r3;']),
    ('nop + cond dm read', ['nop;', 'if eq r1 = dm(i0, m0);']),
    ('comp + cond alu', ['comp(r5, r5);', 'if eq r1 = r2 + r3;']),
    ('comp + not-taken jump + nop', ['comp(r5, r5);', 'if ne jump lb_J%d;', 'lb_J%d: nop;']),
    ('comp + taken jump over nop', ['comp(r5, r5);', 'if eq jump lb_J%d;', 'nop;', 'lb_J%d: nop;']),
    ('comp + taken jump (db)', ['comp(r5, r5);', 'if eq jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;']),
    ('call/rts', ['call lb_F%d;', 'jump lb_A%d;', 'lb_F%d: rts;', 'lb_A%d: nop;']),
    ('call (db)/rts (db)', ['call lb_F%d (db);', 'nop;', 'nop;', 'jump lb_A%d;', 'lb_F%d: rts (db);', 'nop;', 'nop;', 'lb_A%d: nop;']),
    ('dual read split', ['r1 = dm(i0, m0), r2 = pm(i8, m8);'], 'split'),
    ('dual read x4 split', ['r1 = dm(i0, m0), r2 = pm(i8, m8);'] * 4, 'split'),
    ('pm read split', ['r1 = pm(i8, m8);'], 'split'),
    ('dm write + pm read split', ['dm(i0, m0) = r1, r2 = pm(i8, m8);'], 'split'),
    ('simd alu', ['bit set mode1 0x200000;', 'r1 = r2 + r3;', 'bit clr mode1 0x200000;'], 'once'),
    ('simd dual read + alu', ['r3 = r8 + r12, r1 = dm(i0, m0), r2 = pm(i8, m8);'], 'simd'),
    ('simd dual read + alu x4', ['r3 = r8 + r12, r1 = dm(i0, m0), r2 = pm(i8, m8);'] * 4, 'simd'),
    ('simd dm read', ['r1 = dm(i0, m0);'], 'simd'),
    ('simd pm read', ['r1 = pm(i8, m8);'], 'simd'),
]

# Shapes that hang the ADSP-21489 simulator (the run never reaches the exit; the 21571 runs them):
# one-instruction `DM` read and write loops, a two-instruction `NOP` loop, four ALU instructions,
# four SIMD dual reads, a one-instruction SIMD `PM` read. `--skip-hangs` leaves them out.
HANGS_21489 = {'nop x2', 'alu x4', 'dm read', 'dm write', 'simd dual read + alu x4', 'simd pm read'}

# in-loop body split: lines before the last go first, the last carries the loop-end label
NS = (8, 40)


def emit_case(asm, idx, name, body, n, simd, split=False):
    lab = 'lb_L%d_%d' % (idx, n)
    if split:
        asm.append('    i8 = _pscr;')
    asm.append('    r10 = emuclk;')
    if simd:
        asm.append('    bit set mode1 0x200000;')
        asm.append('    nop;')
    asm.append('    lcntr = %d, do %s until lce;' % (n, lab))
    for l in body[:-1]:
        asm.append('    ' + l.replace('%d', '%d_%d' % (idx, n)))
    last = body[-1].replace('%d', '%d_%d' % (idx, n))
    if ': ' in last:   # the last line carries its own label: put it on its own line
        pre, last = last.split(': ', 1)
        asm.append(pre + ':')
    asm.append('%s: %s' % (lab, last))
    if simd:
        asm.append('    bit clr mode1 0x200000;')
        asm.append('    nop;')
    asm += ['    r11 = emuclk;', '    r11 = r11 - r10;', '    dm(i1, m1) = r11;']
    if split:
        asm.append('    i8 = _scr;')


def main(outdir, plus=False, only=None, skip_hangs=False):
    cases = [c for c in BODIES if len(c) < 3 or c[2] != 'once']
    if skip_hangs:
        cases = [c for c in cases if c[0] not in HANGS_21489]
    if only is not None:
        cases = cases[only[0]:only[1]]
    n_words = 2 * len(cases) * len(NS) + 1
    probe = 'probe.' if plus else '_probe'
    asm = ['/* steady-state cost probe */', '#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;',
           '.var _out[%d];' % n_words, '.global _scr;', '.var _scr[64];', '.section/pm seg_pmda;', '.global _pscr;', '.var _pscr[64];', '.section/dm seg_dmda;',
           '.section/pm seg_pmco;', '.global %s;' % probe, '.global _probe_exit;',
           '%s:' % probe, '    leaf_entry;', '    i0 = _scr;', '    i8 = _scr;', '    m0 = 0;', '    m8 = 0;',
           '    l0 = 0;', '    l8 = 0;']
    if plus:
        asm.append('_restart:')
    asm += ['    i1 = _out;', '    m1 = 1;', '    call lb_BODY;', '    call lb_BODY;', '    jump lb_DONE;', '    nop;',
            '    nop;', 'lb_BODY:']
    names = []
    for i, c in enumerate(cases):
        simd = len(c) > 2 and c[2] == 'simd'
        for n in NS:
            emit_case(asm, i, c[0], c[1], n, simd, len(c) > 2 and c[2] == 'split')
            names.append('%s N%d' % (c[0], n))
    asm += ['    rts;', 'lb_DONE:']
    names = names + [x + ' #2' for x in names]
    asm += ['    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % len(names)]
    if plus:
        asm += ['_probe_exit:', '    nop;', '    jump _restart;', '    nop;', '    nop;']
    else:
        asm += ['_probe_exit:']
    asm += ['    leaf_exit;', ('.probe..end:' if plus else '._probe.end:')]
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, 'cost.asm'), 'w').write('\n'.join(asm) + '\n')
    open(os.path.join(outdir, 'cost.c'), 'w').write(
        'extern void probe(void);\nint main(void) { probe(); return 0; }\n')
    json.dump(dict(n_words=len(names) + 1, names=names), open(os.path.join(outdir, 'cost.json'), 'w'))
    print(len(names) + 1)


if __name__ == '__main__':
    rng = None
    for a in sys.argv[2:]:
        if a.startswith('--range='):   # debug: only cases lo:hi
            lo, hi = a[8:].split(':')
            rng = (int(lo), int(hi))
    main(sys.argv[1], '--plus' in sys.argv[2:], rng, '--skip-hangs' in sys.argv[2:])
