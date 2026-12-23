"""Core probe: ASTAT.AF after fixed-point ALU ops and core timer start/stop latency (ADSP-21489).

usage: python gen_core_probe.py <outdir>  -> <outdir>/core.asm, core.c, core.json
Part A (AF): ASTAT bit 10 is preset to 1, one op runs, ASTAT is stored. The model assumes every
fixed-point ALU op clears AF (`alu.rs`); the earlier probes always started from ASTAT = 0.
Part B (timer): TPERIOD = TCOUNT = 1000, TIMEN set, K nops, TCOUNT stored; then TIMEN cleared,
J nops, TCOUNT stored twice (the second 4 nops later shows whether the count stopped).
"""
import json
import os
import sys

AF_OPS = [
    ('add', 'r3 = r1 + r2;'), ('sub', 'r3 = r1 - r2;'), ('and', 'r3 = r1 and r2;'),
    ('or', 'r3 = r1 or r2;'), ('xor', 'r3 = r1 xor r2;'), ('pass', 'r3 = pass r1;'),
    ('not', 'r3 = not r1;'), ('abs', 'r3 = abs r1;'), ('comp', 'comp(r1, r2);'),
    ('avg', 'r3 = (r1 + r2)/2;'), ('min', 'r3 = min(r1, r2);'), ('max', 'r3 = max(r1, r2);'),
    ('inc', 'r3 = r1 + 1;'), ('clip', 'r3 = clip r1 by r2;'), ('fadd', 'f3 = f1 + f2;'),
    ('fcomp', 'comp(f1, f2);'), ('mul', 'r3 = r1 * r2 (ssf);'), ('shift', 'r3 = lshift r1 by 2;'),
    ('nop', 'nop;'),
]
KS = range(0, 7)
JS = range(0, 5)


def main(outdir, plus=None):
    asm = ['/* core probe for ADSP-21489 */', '#include <asm_sprt.h>', '.extern _out;', '.section/pm seg_pmco;',
           '.global _probe;', '.global _probe_exit;', '_probe:', '    leaf_entry;']
    names = []

    def store(reg, name):
        asm.append('    dm(_out + %d) = %s;' % (len(names), reg))
        names.append(name)

    for tag, op in AF_OPS:
        asm += ['    r1 = 5;', '    r2 = 3;', '    r0 = 0x400;', '    astat = r0;', '    ' + op,
                '    r0 = astat;']
        store('r0', 'af.' + tag)
    for k in KS:
        for j in JS:
            asm += ['    bit clr mode2 0x20;', '    r0 = 1000;', '    tperiod = r0;', '    tcount = r0;',
                    '    bit set mode2 0x20;'] + ['    nop;'] * k
            asm.append('    r0 = tcount;')
            store('r0', 'tim.%d_%d.run' % (k, j))
            asm += ['    bit clr mode2 0x20;'] + ['    nop;'] * j + ['    r0 = tcount;']
            store('r0', 'tim.%d_%d.stop' % (k, j))
            asm += ['    nop;'] * 4 + ['    r0 = tcount;']
            store('r0', 'tim.%d_%d.frozen' % (k, j))
    n = len(names) + 1
    asm += ['    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % len(names), '_probe_exit:', '    leaf_exit;', '._probe.end:']
    os.makedirs(outdir, exist_ok=True)
    source = '\n'.join(asm) + '\n'
    program = ('#define NOUT %d\nextern void probe(unsigned *out);\nunsigned out[NOUT];\nvolatile unsigned done;\n'
               'int main(void) { probe(out); done = 0xD0E5; return 0; }\n' % n)
    if plus:   # SHARC+ C symbols have no leading underscore: the assembly owns the output array
        source = source.replace('.extern _out;', '.section/dm seg_dmda;\n.global _out;\n.var _out[%d];' % n)
        source = source.replace('.global _probe;', '.global probe.;').replace('\n_probe:\n', '\nprobe.:\n')
        source = source.replace('._probe.end:', '.probe..end:')
        program = 'extern void probe(void);\nint main(void) { probe(); return 0; }\n'
    open(os.path.join(outdir, 'core.asm'), 'w').write(source)
    open(os.path.join(outdir, 'core.c'), 'w').write(program)
    json.dump(dict(n_words=n, names=names), open(os.path.join(outdir, 'core.json'), 'w'))
    print(n)


if __name__ == '__main__':
    main(*sys.argv[1:])   # a second argument `--plus` builds for the ADSP-21571
