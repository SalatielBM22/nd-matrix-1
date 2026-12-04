"""Context probe for the cycle costs (bean ns4-f8ya follow-ups), ADSP-21489 and ADSP-21571 (`--plus`).

usage: python gen_ctx_probe.py <outdir> [--plus]  -> <outdir>/ctx.asm, ctx.c, ctx.json
Three groups, each case one `EMUCLK` pair run twice (cold, warm; the stored word is cycles + 1):
 * `ent`: the same `LCNTR` loop (N = 2, 4 passes, body 4 to 5) in different surroundings: after an
   ALU instruction, a read, a DAG load, in a nest, back to back. The model's cost minus these gives
   the loop-entry extra per context (the +1 cells of `../sharc-loops.md` are context dependent).
 * `br`: calls, returns and jumps inside and outside a hardware loop, and conditional jumps after
   flag setting and non-flag-setting instructions (the flag stall).
 * `blk`: a `DM` + `PM` dual read with the `PM` address `+k` words from the `DM` address (`i8` is
   loaded before the timed region), to find the block boundary of the same-block conflict.
Own source, no vendor code. `%d` is a unique number, labels start with `lb_`.
"""
import json
import os
import sys

LOOP = ['lcntr = %d, do lb_M%%d until lce;' ]


def loop(n, body):
    """`LCNTR` loop of n passes over `body` instructions (the last one carries the end label)."""
    return ['lcntr = %d, do lb_M%%d until lce;' % n] + ['nop;'] * (body - 1) + ['lb_M%d: nop;']


ENT = [
    ('ent n2 b5 plain', loop(2, 5) + ['nop;', 'nop;']),
    ('ent n2 b5 after alu', ['r1 = r2 + r3;'] + loop(2, 5) + ['nop;', 'nop;']),
    ('ent n2 b5 after dm read', ['r1 = dm(i0, m0);'] + loop(2, 5) + ['nop;', 'nop;']),
    ('ent n2 b5 after 3 nops', ['nop;'] * 3 + loop(2, 5) + ['nop;', 'nop;']),
    ('ent n2 b5 after dag load', ['m1 = 1;'] + loop(2, 5) + ['nop;', 'nop;']),
    ('ent n2 b5 followed by alu', loop(2, 5) + ['r1 = r2 + r3;', 'r4 = r5 + r6;']),
    ('ent n2 b5 followed by dm read', loop(2, 5) + ['r1 = dm(i0, m0);', 'r4 = dm(i0, m0);']),
    ('ent n2 b5 followed by nothing', loop(2, 5)),
    ('ent n2 b5 alu body', ['lcntr = 2, do lb_M%d until lce;'] + ['r1 = r2 + r3;'] * 4 + ['lb_M%d: r4 = r5 + r6;', 'nop;', 'nop;']),
    ('ent n2 b5 dm read body', ['lcntr = 2, do lb_M%d until lce;'] + ['r1 = dm(i0, m0);'] * 4 + ['lb_M%d: r4 = dm(i0, m0);', 'nop;', 'nop;']),
    ('ent n4 b4 plain', loop(4, 4) + ['nop;', 'nop;']),
    ('ent n4 b4 after alu', ['r1 = r2 + r3;'] + loop(4, 4) + ['nop;', 'nop;']),
    ('ent n3 b5 plain', loop(3, 5) + ['nop;', 'nop;']),
    ('ent two loops back to back', loop(2, 5) + ['lcntr = 2, do lb_N%d until lce;', 'nop;', 'nop;', 'nop;', 'nop;', 'lb_N%d: nop;', 'nop;', 'nop;']),
    ('ent nest outer 3 inner 2 b5', ['lcntr = 3, do lb_O%d until lce;', 'nop;'] + loop(2, 5) + ['lb_O%d: nop;', 'nop;', 'nop;']),
    ('ent nest outer 3 inner 2 b5 gap 2', ['lcntr = 3, do lb_O%d until lce;', 'nop;'] + loop(2, 5) + ['nop;', 'lb_O%d: nop;', 'nop;', 'nop;']),
]

# nests: outer k passes around an inner N = 2, 5-instruction loop, to price re-entries
NEST = [('nest outer %d inner 2 b5' % k, ['lcntr = %d, do lb_O%%d until lce;' % k, 'nop;'] + loop(2, 5) + ['lb_O%d: nop;', 'nop;', 'nop;']) for k in (1, 2, 3, 4, 6, 8)]
NEST += [('nest outer %d inner 2 b5 inner last' % k, ['lcntr = %d, do lb_O%%d until lce;' % k, 'nop;', 'nop;', 'lcntr = 2, do lb_M%d until lce;', 'nop;', 'nop;', 'nop;', 'nop;', 'lb_M%d: nop;', 'lb_O%d: nop;', 'nop;', 'nop;']) for k in (2, 4)]

# a loop of 4 passes over `nop`, body instruction under test, `nop`; subroutines sit after the loop
SUB = ['jump lb_A%d;', 'lb_F%d: rts;', 'lb_G%d: rts (db);', 'nop;', 'nop;', 'lb_A%d: nop;']
BR = [
    ('br loop control (no branch)', ['lcntr = 4, do lb_M%d until lce;', 'nop;', 'nop;', 'nop;', 'lb_M%d: nop;'] + SUB),
    ('br loop call/rts', ['lcntr = 4, do lb_M%d until lce;', 'nop;', 'call lb_F%d;', 'nop;', 'lb_M%d: nop;'] + SUB),
    ('br loop call (db)/rts (db)', ['lcntr = 4, do lb_M%d until lce;', 'call lb_G%d (db);', 'nop;', 'nop;', 'nop;', 'lb_M%d: nop;'] + SUB),
    ('br loop jump forward', ['lcntr = 4, do lb_M%d until lce;', 'nop;', 'jump lb_J%d;', 'lb_J%d: nop;', 'lb_M%d: nop;'] + SUB),
    ('br loop jump (db) forward', ['lcntr = 4, do lb_M%d until lce;', 'nop;', 'jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;', 'lb_M%d: nop;'] + SUB),
    ('br straight call/rts', ['nop;', 'call lb_F%d;', 'nop;', 'nop;', 'nop;'] + SUB),
    ('br straight jump', ['nop;', 'jump lb_J%d;', 'lb_J%d: nop;', 'nop;', 'nop;']),
    ('br straight jump (db)', ['nop;', 'jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;', 'nop;']),
    # flag stall before a conditional jump
    ('fl comp then taken jump', ['r1 = 0;', 'comp(r1, r1);', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl comp nop then taken jump', ['r1 = 0;', 'comp(r1, r1);', 'nop;', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl comp nop nop then taken jump', ['r1 = 0;', 'comp(r1, r1);', 'nop;', 'nop;', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl add then taken jump', ['r2 = 0;', 'r3 = 0;', 'r1 = r2 + r3;', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl add then not-taken jump', ['r2 = 1;', 'r3 = 1;', 'r1 = r2 + r3;', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl multiply then taken jump', ['r2 = 0;', 'r3 = 0;', 'r1 = r2 * r3 (ssf);', 'if not mv jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl dm read then taken jump (stale flags)', ['r1 = 0;', 'comp(r1, r1);', 'nop;', 'nop;', 'r4 = dm(i0, m0);', 'if eq jump lb_J%d;', 'lb_J%d: nop;']),
    ('fl comp then cond compute', ['r1 = 0;', 'comp(r1, r1);', 'if eq r2 = r2 + r3;', 'nop;']),
    ('fl comp then cond dm read', ['r1 = 0;', 'comp(r1, r1);', 'if eq r2 = dm(i0, m0);', 'nop;']),
    ('fl comp then taken jump (db)', ['r1 = 0;', 'comp(r1, r1);', 'if eq jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;']),
    ('fl comp then not-taken jump (db)', ['r1 = 1;', 'comp(r1, r1);', 'if ne jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;']),
]

# PM address offsets (words) from the DM scratch array; `_scr` is at the start of the DM data block
OFFSETS = [0x10, 0x100, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x6000, 0x8000, 0xA000]
BLK = [('blk dual read pm=scr+0x%X x4' % k, ['r1 = dm(i0, m0), r2 = pm(i8, m8);'] * 4, k) for k in OFFSETS]


def main(outdir, plus=False, groups='ent,br,blk'):
    cases = []
    if 'ent' in groups:
        cases += [(n, ls, None) for n, ls in ENT]
    if 'nest' in groups:
        cases += [(n, ls, None) for n, ls in NEST]
    if 'br' in groups:
        cases += [(n, ls, None) for n, ls in BR]
    if 'blk' in groups:
        cases += [(n, ls, k) for n, ls, k in BLK]
    probe = 'probe.' if plus else '_probe'
    n = 2 * len(cases) + 1
    asm = ['/* context probe */', '#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;', '.var _out[%d];' % n,
           '.global _scr;', '.var _scr[64];', '.section/pm seg_pmco;', '.global %s;' % probe, '.global _probe_exit;',
           '%s:' % probe, '    leaf_entry;', '    i0 = _scr;', '    i8 = _scr;', '    m0 = 0;', '    m8 = 0;', '    l0 = 0;', '    l8 = 0;']
    if plus:
        asm.append('_restart:')
    asm += ['    i1 = _out;', '    m1 = 1;', '    call lb_BODY;', '    call lb_BODY;', '    jump lb_DONE;', '    nop;', '    nop;', 'lb_BODY:']
    for i, (name, ins, off) in enumerate(cases):
        if off is not None:
            asm.append('    i8 = _scr + %d;' % off)
        asm.append('    r10 = emuclk;')
        for l in ins:
            l = l.replace('%d', str(i))
            asm.append(('    ' + l) if not l.startswith('lb_') else l)
        asm += ['    r11 = emuclk;', '    r11 = r11 - r10;', '    dm(i1, m1) = r11;']
        if off is not None:
            asm.append('    i8 = _scr;')
    names = [c[0] for c in cases]
    names = names + [x + ' #2' for x in names]
    asm += ['    rts;', 'lb_DONE:', '    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % len(names)]
    if plus:
        asm += ['_probe_exit:', '    nop;', '    jump _restart;', '    nop;', '    nop;']
    else:
        asm += ['_probe_exit:']
    asm += ['    leaf_exit;', ('.probe..end:' if plus else '._probe.end:')]
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, 'ctx.asm'), 'w').write('\n'.join(asm) + '\n')
    open(os.path.join(outdir, 'ctx.c'), 'w').write('extern void probe(void);\nint main(void) { probe(); return 0; }\n')
    json.dump(dict(n_words=n, names=names), open(os.path.join(outdir, 'ctx.json'), 'w'))
    print(n)


if __name__ == '__main__':
    g = [a[9:] for a in sys.argv[2:] if a.startswith('--groups=')]
    main(sys.argv[1], '--plus' in sys.argv[2:], g[0] if g else 'ent,br,blk')
