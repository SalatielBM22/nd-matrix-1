"""Arithmetic-loop probe (DO ... UNTIL cond and counter loops) for the ADSP-21489 simulator.

usage: python gen_loops_probe.py <outdir> [loops|entry|branch|simd|trace|exit] [--plus]  -> <outdir>/loops.asm, loops.c, loops.json
Every case runs one loop whose body decrements R0 once per pass (at body index p, the other body
instructions are NOPs); the final R0 gives the number of passes the loop executed. One word of
output per case (the final R0), then the done flag 0xD0E5.
"""
import json
import os
import sys

CONDS = ['eq', 'ne', 'lt', 'ge', 'gt', 'le']
NS = range(1, 7)
KS = range(0, 9)
# `eq`, `ge` and `gt` are true only for a few counter values: with a small K the sampled state can
# already have passed them and the loop never ends, so they start at K = 4
SAFE_FROM = {'eq': 4, 'ge': 4, 'gt': 4}


def cases():
    out = []
    for cond in CONDS:
        for n in NS:
            for p in range(n):
                for k in KS:
                    if k < SAFE_FROM.get(cond, 0):
                        continue
                    out.append(dict(kind='until', cond=cond, n=n, p=p, k=k))
    for n in NS:
        for p in range(n):
            for k in range(1, 10):
                out.append(dict(kind='lce', cond='lce', n=n, p=p, k=k))
    return out


def cases_entry():
    """Conditions that already hold when the loop is entered: six stores after the loop show when
    the trailing iterations run."""
    out = []
    for cond in ('ne', 'ge'):
        for n in NS:
            for p in range(n):
                for k in (4, 7):
                    out.append(dict(kind='until', cond=cond, n=n, p=p, k=k))
    return out


def cases_branch():
    """A jump to the next instruction inside the loop body (not the last three instructions, which
    the assembler rejects), at body index q: does a taken jump change where the condition is sampled?"""
    out = []
    for cond in ('ne', 'lt', 'le', 'eq'):
        for n in range(2, 7):
            for q in range(n - 1):
                for p in range(n):
                    if p == q:
                        continue
                    for k in (4, 6):
                        out.append(dict(kind='until', cond=cond, n=n, p=p, k=k, q=q))
    return out


def cases_simd():
    """The loop runs in SIMD mode (PEYEN): PEy's counter S0 starts at K + d, so the loop ends when
    both elements satisfy the condition, or when only PEx does. `eq` only with d = 0: with d != 0 the
    two counters never are zero in the same pass and the loop would not end."""
    out = []
    for cond in ('ne', 'lt', 'le', 'eq'):
        for n in (1, 2, 3, 4, 5):
            for p in range(n):
                for k in (4, 6):
                    for d in ((0,) if cond == 'eq' else (-3, 0, 3)):
                        out.append(dict(kind='until', cond=cond, n=n, p=p, k=k, d=d))
    return out


def cases_trace():
    """Which body instructions execute: every instruction other than the counter (last index) and
    the jump is `modify(i<j>, m5)`, which sets no flags, and I0..I5 are stored after the loop."""
    out = []
    for cond in ('ne', 'lt', 'eq'):
        for n in range(2, 7):
            for q in [-1] + list(range(n - 1)):
                out.append(dict(kind='until', cond=cond, n=n, p=n - 1, k=4, q=q, trace=True))
    return out


def cases_exit():
    """The jump at body index N-2 and the counter before it, so the jump decides the exit: does the
    last instruction (`modify(i<n-1>, m5)`) still run? `q = -1` is the same loop without the jump."""
    out = []
    for cond in ('ne', 'lt', 'le', 'eq'):
        for n in range(3, 7):
            for p in range(n - 2):
                for q in (-1, n - 2):
                    for k in (4, 6):
                        out.append(dict(kind='until', cond=cond, n=n, p=p, k=k, q=q, trace=True))
    return out


def body(c, i):
    lab = 'lp_%d' % i
    lines = []
    for j in range(c['n']):
        ins = 'r0 = r0 - 1;' if j == c['p'] else ('modify(i%d, m5);' % j if c.get('trace') else 'nop;')
        if j == c.get('q', -1):
            ins = 'jump %s_t;' % lab
        if j == c.get('q', -2) + 1:
            ins = '%s_t: %s' % (lab, ins)
        lines.append(('%s: %s' % (lab, ins)) if j == c['n'] - 1 else ins)
    return lab, lines


def main(outdir, variant='loops', plus=None):
    cs = dict(loops=cases, entry=cases_entry, branch=cases_branch, simd=cases_simd, trace=cases_trace,
              exit=cases_exit)[variant]()
    stores = dict(loops=2, entry=6, branch=2, simd=4, trace=8, exit=8)[variant]
    asm = ['/* arithmetic-loop probe for ADSP-21489 (see ../sharc-sequencer.md) */', '#include <asm_sprt.h>',
           '.extern _out;', '.section/pm seg_pmco;', '.global _probe;', '.global _probe_exit;', '_probe:',
           '    leaf_entry;', '    i2 = r4;', '    m5 = 1;']
    for i, c in enumerate(cs):
        lab, lines = body(c, i)
        asm.append('    r0 = %d;' % c['k'])
        if variant in ('trace', 'exit'):
            asm += ['    i%d = 0;' % j for j in range(6)]
        if variant == 'simd':
            asm += ['    s0 = %d;' % (c['k'] + c['d']), '    bit set mode1 0x200000;', '    nop;', '    nop;']
        if c['kind'] == 'until':
            asm += ['    r15 = 1;', '    r15 = pass r15;', '    do %s until %s;' % (lab, c['cond'])]
        else:
            asm.append('    lcntr = %d, do %s until lce;' % (c['k'], lab))
        asm += ['    ' + l for l in lines]
        if variant in ('trace', 'exit'):
            asm += ['    dm(_out + %d) = r0;' % (stores * i), '    dm(_out + %d) = r0;' % (stores * i + 1)]
            asm += ['    dm(_out + %d) = i%d;' % (stores * i + 2 + j, j) for j in range(6)]
            continue
        if variant == 'simd':
            asm += ['    bit clr mode1 0x200000;', '    nop;', '    nop;', '    nop;']
            asm += ['    dm(_out + %d) = r0;' % (stores * i), '    dm(_out + %d) = s0;' % (stores * i + 1)]
            asm += ['    dm(_out + %d) = r0;' % (stores * i + 2), '    dm(_out + %d) = r0;' % (stores * i + 3)]
            continue
        # two stores by absolute address: the first directly after the loop, the second one
        # instruction later, so a skipped instruction after the loop shows up as a sentinel
        asm += ['    dm(_out + %d) = r0;' % (stores * i + j) for j in range(stores)]
    asm += ['    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % (stores * len(cs)), '_probe_exit:', '    leaf_exit;', '._probe.end:']
    os.makedirs(outdir, exist_ok=True)
    n = stores * len(cs) + 1
    source = '\n'.join(asm) + '\n'
    program = ('/* Runs on the CCES ADSP-21489 simulator; results are saved from the Memory Browser. */\n'
               '#define NOUT %d\nextern void probe(unsigned *out);\nunsigned out[NOUT];\nvolatile unsigned done;\n'
               'int main(void) { probe(out); done = 0xD0E5; return 0; }\n' % n)
    if plus:   # SHARC+ C symbols have no leading underscore: the assembly owns the output array
        source = source.replace('.extern _out;', '.section/dm seg_dmda;\n.global _out;\n.var _out[%d];' % n)
        source = source.replace('.global _probe;', '.global probe.;').replace('\n_probe:\n', '\nprobe.:\n')
        source = source.replace('._probe.end:', '.probe..end:')
        program = 'extern void probe(void);\nint main(void) { probe(); return 0; }\n'
    open(os.path.join(outdir, variant + '.asm'), 'w').write(source)
    open(os.path.join(outdir, variant + '.c'), 'w').write(program)
    json.dump(dict(n_words=n, cases=cs), open(os.path.join(outdir, variant + '.json'), 'w'))
    with open(os.path.join(outdir, variant + '_cases.txt'), 'w') as f:
        # kind cond n p k q d: q is the index of the jump in the body (-1: none), d the PEy offset (simd)
        f.write(''.join('%s %s %d %d %d %d %d\n' % (c['kind'], c['cond'], c['n'], c['p'], c['k'],
                                                  c.get('q', -1), c.get('d', 0)) for c in cs))
    print(n)


if __name__ == '__main__':
    main(*sys.argv[1:])   # a third argument `--plus` builds for the ADSP-21571
