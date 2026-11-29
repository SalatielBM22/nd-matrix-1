"""Cycle-cost probe (EMUCLK deltas) for the ADSP-21489 simulator.

usage: python gen_cycle_probe.py <outdir>  -> <outdir>/cycle.asm, cycle.c, cycle.json
Each case reads EMUCLK, runs a short instruction sequence and reads EMUCLK again; the stored word is
the difference, which includes the cost of the second EMUCLK read itself (1 cycle). Every case runs
twice (the second pass shows any first-run or cache effect). The model counts 1 cycle per
instruction (`timer.rs`); the simulator does not.
"""
import json
import os
import sys

# (name, instructions); `%d` is replaced by a unique number so labels do not clash. Labels use the
# prefix `lb_` because L1, A1, F1, M1 are register names.
CASES = [
    ('nop x1', ['nop;']),
    ('nop x4', ['nop;'] * 4),
    ('jump next', ['jump lb_J%d;', 'lb_J%d: nop;']),
    ('jump (db) 2 nop', ['jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;']),
    ('if eq jump taken', ['r1 = 0;', 'comp(r1, r1);', 'if eq jump lb_J%d;', 'nop;', 'lb_J%d: nop;']),
    ('if ne jump not taken', ['r1 = 0;', 'comp(r1, r1);', 'if ne jump lb_J%d;', 'nop;', 'lb_J%d: nop;']),
    ('comp then 3 nops', ['r1 = 0;', 'comp(r1, r1);', 'nop;', 'nop;', 'nop;']),
    ('call/rts', ['call lb_F%d;', 'jump lb_A%d;', 'lb_F%d: rts;', 'lb_A%d: nop;']),
    ('call (db)/rts (db)', ['call lb_F%d (db);', 'nop;', 'nop;', 'jump lb_A%d;', 'lb_F%d: rts (db);', 'nop;', 'nop;', 'lb_A%d: nop;']),
    ('lcntr 4 loop of 1', ['lcntr = 4, do lb_M%d until lce;', 'lb_M%d: nop;']),
    ('lcntr 4 loop of 3', ['lcntr = 4, do lb_M%d until lce;', 'nop;', 'nop;', 'lb_M%d: nop;']),
    ('pm read', ['r1 = pm(0, i8);']),
    ('dm read x2', ['r1 = dm(0, i0);', 'r2 = dm(0, i0);']),
    ('dm+pm dual read', ['r1 = dm(i0, m0), r2 = pm(i8, m8);']),
]


def main(outdir):
    asm = ['/* cycle-cost probe for ADSP-21489 */', '#include <asm_sprt.h>', '.extern _out;', '.section/pm seg_pmco;',
           '.global _probe;', '.global _probe_exit;', '_probe:', '    leaf_entry;', '    i0 = _out;', '    i8 = _out;', '    m0 = 0;', '    m8 = 0;']
    names = []
    for rep in range(2):
        for i, (name, ins) in enumerate(CASES):
            tag = rep * 100 + i
            asm.append('    r10 = emuclk;')
            asm += ['    ' + l.replace('%d', str(tag)) for l in ins]
            asm += ['    r11 = emuclk;', '    r11 = r11 - r10;', '    dm(_out + %d) = r11;' % len(names)]
            names.append(name + (' #2' if rep else ''))
    n = len(names) + 1
    asm += ['    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % len(names), '_probe_exit:', '    leaf_exit;', '._probe.end:']
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, 'cycle.asm'), 'w').write('\n'.join(asm) + '\n')
    open(os.path.join(outdir, 'cycle.c'), 'w').write(
        '#define NOUT %d\nextern void probe(unsigned *out);\nunsigned out[NOUT];\nvolatile unsigned done;\n'
        'int main(void) { probe(out); done = 0xD0E5; return 0; }\n' % n)
    json.dump(dict(n_words=n, names=names), open(os.path.join(outdir, 'cycle.json'), 'w'))
    print(n)


if __name__ == '__main__':
    main(sys.argv[1])
