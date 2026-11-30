"""Loop cycle-cost, nested-loop and loop-condition probe (EMUCLK deltas) for the ADSP-21489 / ADSP-21571 simulators.

usage: python gen_loopcost_probe.py <outdir> <loops|nest|cond|lcenot|sfnot> [--plus] [--only SUBSTR --tag NAME]
       -> <outdir>/<variant>.asm, <variant>.c, <variant>.json (names, 3 words per case and pass)

Every case reads EMUCLK, runs one loop (or loop nest), reads EMUCLK again and stores three words:
the cycle difference (it includes the 1 cycle of the second EMUCLK read and the 2 padding NOPs after
the loop), `I0` (the number of executions of the innermost body: `r3 = dm(i0, m5)` or `modify(i0, m5)`
post-increments it) and `I2` (executions of the extra outer-body instructions). The whole case list
is one subroutine called twice, so the second pass runs the SAME code warm (the first pass shows the
first-run cost). Case names encode the parameters, e.g. `lcntr N4 B3`.

Variants (one .dxe each, so a hang in one cannot lose the others):
  loops   `LCNTR` loops (count N, body B instructions) and `DO UNTIL eq/lt` loops (counter K).
  nest    two and three level nests (inner count reload on every outer pass, instructions between the
          loop ends; a shared last instruction is rejected by the assembler), counter and arithmetic mixed.
  cond    `DO UNTIL` on AV, AC, FLAG0..3_IN, SF and their `NOT` forms.
  sfnot   `DO UNTIL NOT SF` (halts the 21489 simulator; run on the 21571 only).
  lcenot  `NOT LCE` and `LCE` as an arithmetic condition without a counter (may hang: run last).
"""
import json
import os
import sys

NOP = 'nop;'
CNT = 'r3 = dm(i0, m5);'            # counts one pass of the innermost body in I0
ADD = 'r1 = r1 + r2, r3 = dm(i0, m5);'   # flag setter that also counts in I0


def body(n, at, ins, label, fill=NOP):
    """`n` instructions; `ins` (a list) sits at indices `at...`; the last one carries `label`."""
    lines = [fill] * n
    for j, i in enumerate(ins):
        lines[at + j] = i
    lines[-1] = '%s: %s' % (label, lines[-1])
    return lines


def cases_loops():
    cs = []
    for n_ in (1, 2, 3, 4, 8):
        for b in range(1, 7):
            cs.append(dict(name='lcntr N%d B%d' % (n_, b), kind='lcntr', n=n_, b=b))
    for cond, ks in (('eq', (4, 6)), ('lt', (1, 3, 5))):
        for k in ks:
            for b in range(1, 7):
                for pos in sorted({0, b - 1}):
                    cs.append(dict(name='until %s K%d B%d p%d' % (cond, k, b, pos), kind='until', cond=cond, k=k, b=b, pos=pos))
    return cs


def cases_nest():
    cs = []
    # two levels, counter loops. pre/post = extra instructions in the outer body before/after the inner
    # loop. A shared last instruction (post = 0) is rejected by the assembler (ea2018, also for
    # `do (pc, n)`), so every loop has its own end instruction here
    for no in (2, 3):
        for ni in (1, 2, 4):
            for bi in (1, 2, 3):
                for pre, post in ((0, 1), (0, 2), (0, 3), (1, 1), (2, 2)):
                    cs.append(dict(name='nest2 No%d Ni%d Bi%d pre%d post%d' % (no, ni, bi, pre, post), kind='nest2',
                                   no=no, ni=ni, bi=bi, pre=pre, post=post))
    # three levels
    for ni in (1, 3):
        for bi in (1, 2):
            for post_i, post_m in ((1, 1), (2, 1), (1, 2), (2, 2), (3, 3)):
                cs.append(dict(name='nest3 No2 Nm2 Ni%d Bi%d posti%d postm%d' % (ni, bi, post_i, post_m), kind='nest3',
                               ni=ni, bi=bi, post_i=post_i, post_m=post_m))
    # counter outer, arithmetic inner (the inner counter is reloaded and the flags cleared every outer pass)
    for no in (2, 3):
        for k in (3, 5):
            for bi in (1, 2, 3, 4):
                for post in (1, 2, 3):
                    cs.append(dict(name='nest2 lcntr-outer until-lt-inner No%d K%d Bi%d post%d' % (no, k, bi, post),
                                   kind='nest_ul', no=no, k=k, bi=bi, post=post))
    # arithmetic outer, counter inner (the outer condition is `lt`: it holds once r1 went below zero)
    for k in (2, 3):
        for ni in (1, 2, 3):
            for bi in (1, 2, 3):
                for post in (1, 2, 3):
                    cs.append(dict(name='nest2 until-lt-outer lcntr-inner K%d Ni%d Bi%d post%d' % (k, ni, bi, post),
                                   kind='nest_lu', k=k, ni=ni, bi=bi, post=post))
    return cs


def cases_cond():
    cs = []
    for base in ('av', 'ac'):
        for neg in (False, True):
            for init in (0, 1):
                for n in range(1, 6):
                    for pos in sorted({0, n - 1}):
                        cond = ('not ' if neg else '') + base
                        cs.append(dict(name='until %s i%d B%d p%d' % (cond, init, n, pos), kind='flagop', cond=cond,
                                       base=base, init=init, b=n, pos=pos))
    for pin in (0, 3):
        for neg in (False, True):
            for k in (2, 4):
                for n in range(2, 6):
                    for pos in sorted({0, n - 2}):
                        cond = ('not ' if neg else '') + 'flag%d_in' % pin
                        cs.append(dict(name='until %s K%d B%d p%d' % (cond, k, n, pos), kind='pin', cond=cond, pin=pin,
                                       k=k, b=n, pos=pos))
    for pin in (1, 2):
        for neg in (False, True):
            cond = ('not ' if neg else '') + 'flag%d_in' % pin
            cs.append(dict(name='until %s K3 B3 p1' % cond, kind='pin', cond=cond, pin=pin, k=3, b=3, pos=1))
    # `DO UNTIL NOT SF` halts the ADSP-21489 simulator before the first loop pass (variant `sfnot`)
    for neg in (False,):
        for n in range(1, 6):
            for pos in sorted({0, n - 1}):
                cond = ('not ' if neg else '') + 'sf'
                cs.append(dict(name='until %s B%d p%d' % (cond, n, pos), kind='sf', cond=cond, b=n, pos=pos))
    return cs


def cases_sfnot():
    return [dict(name='until not sf B%d p0' % n, kind='sf', cond='not sf', b=n, pos=0) for n in (1, 2, 3)]


def cases_lcenot():
    cs = []
    # `lcntr = N` then an arithmetic loop whose condition is LCE or NOT LCE: the counter never decrements
    # in an arithmetic loop, so with N = 1 LCE is true (counter expired) and NOT LCE false, and the reverse for N = 2
    for n_ in (1, 2):
        for cond in ('lce', 'not lce'):
            for b in (2, 3, 4):
                cs.append(dict(name='until %s lcntr%d B%d' % (cond, n_, b), kind='lcecond', cond=cond, n=n_, b=b))
    return cs


def emit(i, c):
    """(setup lines, measured lines, extra i2 flag) of case `i`."""
    lo, lm, li = 'lb_O%d' % i, 'lb_M%d' % i, 'lb_I%d' % i
    setup = ['i0 = _scr;', 'i2 = _scr;', 'r2 = -1;', 'r15 = 1;', 'r15 = pass r15;']
    k = c['kind']
    if k == 'lcntr':
        m = ['lcntr = %d, do %s until lce;' % (c['n'], li)] + body(c['b'], c['b'] - 1, [CNT], li)
    elif k == 'until':
        setup.append('r1 = %d;' % c['k'])
        m = ['do %s until %s;' % (li, c['cond'])] + body(c['b'], c['pos'], [ADD], li)
    elif k == 'nest2':
        m = ['lcntr = %d, do %s until lce;' % (c['no'], lo)] + [NOP] * 0
        pre = ['modify(i2, m5);'] * c['pre']
        m += pre
        m.append('lcntr = %d, do %s until lce;' % (c['ni'], li))
        inner = body(c['bi'], c['bi'] - 1, ['modify(i0, m5);'], li)
        m += inner
        post = ['modify(i2, m5);'] * c['post']
        post[-1] = '%s: %s' % (lo, post[-1])
        m += post
    elif k == 'nest3':
        lmid = lm
        m = ['lcntr = 2, do %s until lce;' % lo, 'lcntr = 2, do %s until lce;' % lmid, 'lcntr = %d, do %s until lce;' % (c['ni'], li)]
        inner = body(c['bi'], c['bi'] - 1, ['modify(i0, m5);'], li)
        pi = ['modify(i2, m5);'] * c['post_i']
        pm = ['modify(i2, m5);'] * c['post_m']
        m += inner
        pi[-1] = '%s: %s' % (lmid, pi[-1])
        m += pi
        pm[-1] = '%s: %s' % (lo, pm[-1])
        m += pm
    elif k == 'nest_ul':
        m = ['lcntr = %d, do %s until lce;' % (c['no'], lo), 'r1 = %d;' % c['k'], 'r15 = pass r15;',
             'do %s until lt;' % li]
        m += body(c['bi'], c['bi'] - 1, ['r1 = r1 + r2, r3 = dm(i0, m5);'], li)
        post = ['modify(i2, m5);'] * c['post']
        post[-1] = '%s: %s' % (lo, post[-1])
        m += post
    elif k == 'nest_lu':
        setup.append('r1 = %d;' % c['k'])
        m = ['do %s until lt;' % lo, 'lcntr = %d, do %s until lce;' % (c['ni'], li)]
        m += body(c['bi'], c['bi'] - 1, ['modify(i0, m5);'], li)
        post = ['modify(i2, m5);'] * (c['post'] - 1) + ['r1 = r1 + r2;']
        post[-1] = '%s: %s' % (lo, post[-1])
        m += post
    elif k == 'flagop':
        # r2 = 0x7FFFFFFF (AV alternates every pass) or 0xC0000000 (AC is set from the second pass)
        step = 0x7FFFFFFF if c['base'] == 'av' else 0xC0000000
        start = (0, 0x7FFFFFFF)[c['init']] if c['base'] == 'av' else (0, 0x40000000)[c['init']]
        setup += ['r1 = 0x%X;' % start, 'r2 = 0x%X;' % step]
        m = ['do %s until %s;' % (li, c['cond'])] + body(c['b'], c['pos'], [ADD], li)
    elif k == 'pin':
        # FLAGS bit 2n+1 = output enable, bit 2n = level: r1 counts up from 3 - K (pin n), shifted to pair n
        sh = 2 * c['pin']
        setup += ['r1 = 0x%X;' % (((3 - c['k']) << sh) & 0xFFFFFFFF), 'r2 = 0x%X;' % (1 << sh)]
        ins = ['flags = r1;', 'r1 = r1 + r2, r3 = dm(i0, m5);']
        m = ['do %s until %s;' % (li, c['cond'])] + body(c['b'], c['pos'], ins, li)
    elif k == 'sf':
        setup += ['r1 = 0x5A5A5A5A;', 'r2 = 8;', 'r4 = 0;', 'bffwrp = r4;']
        m = ['do %s until %s;' % (li, c['cond'])] + body(c['b'], c['pos'], ['bitdep r1 by r2, r3 = dm(i0, m5);'], li)
    elif k == 'lcecond':
        setup.append('lcntr = %d;' % c['n'])
        m = ['do %s until %s;' % (li, c['cond'])] + body(c['b'], c['b'] - 1, [CNT], li)
    else:
        raise ValueError(k)
    return setup, m


def main(outdir, variant, plus=False, only=None, tag=None):
    cs = dict(loops=cases_loops, nest=cases_nest, cond=cases_cond, lcenot=cases_lcenot, sfnot=cases_sfnot)[variant]()
    if only:   # a subset (to isolate a case that hangs); files are named <tag>.*
        cs = [c for c in cs if only in c['name']]
    variant = tag or variant
    probe = 'probe.' if plus else '_probe'
    n_words = 2 * 3 * len(cs) + 1
    asm = ['/* loop cost probe: %s */' % variant, '#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;', '.var _out[%d];' % n_words,
           '.global _scr;', '.var _scr[96];', '.section/pm seg_pmco;', '.global %s;' % probe, '.global _probe_exit;', '%s:' % probe,
           '    leaf_entry;', '    l0 = 0;', '    l1 = 0;', '    l2 = 0;', '    m1 = 1;', '    m5 = 1;']
    if plus:
        asm.append('_restart:')
    asm += ['    i1 = _out;', '    call lb_BODY;', '    call lb_BODY;', '    jump lb_DONE;', '    nop;', '    nop;', 'lb_BODY:']
    for i, c in enumerate(cs):
        setup, m = emit(i, c)
        asm += ['    ' + s for s in setup]
        asm.append('    r10 = emuclk;')
        asm += ['    ' + s for s in m]
        asm += ['    nop;', '    nop;', '    r11 = emuclk;', '    r11 = r11 - r10;', '    dm(i1, m1) = r11;',
                '    r4 = i0;', '    dm(i1, m1) = r4;', '    r4 = i2;', '    dm(i1, m1) = r4;']
    asm += ['    rts;', 'lb_DONE:', '    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % (n_words - 1)]
    if plus:   # the debugger cannot set PC on the SHARC+ simulator: the exit breakpoint is followed by a restart
        asm += ['_probe_exit:', '    nop;', '    jump _restart;', '    nop;', '    nop;']
    else:
        asm += ['_probe_exit:']
    asm += ['    leaf_exit;', ('.probe..end:' if plus else '._probe.end:')]
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, variant + '.asm'), 'w').write('\n'.join(asm) + '\n')
    open(os.path.join(outdir, variant + '.c'), 'w').write('extern void probe(void);\nint main(void) { probe(); return 0; }\n')
    names = [c['name'] for c in cs] + [c['name'] + ' #2' for c in cs]
    json.dump(dict(n_words=n_words, names=names), open(os.path.join(outdir, variant + '.json'), 'w'))
    print(n_words)


if __name__ == '__main__':
    a = sys.argv[3:]
    opt = lambda k: a[a.index(k) + 1] if k in a else None
    main(sys.argv[1], sys.argv[2], '--plus' in a, opt('--only'), opt('--tag'))
