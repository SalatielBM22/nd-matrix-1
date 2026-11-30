"""Interrupt entry-latency probe for the ADSP-21489 simulator (`ENTRY_STALL` in `interrupts.rs`).

usage: python gen_irq_entry_probe.py <outdir> [A3 B12 I10 ...]      -> <outdir>/irqentry.asm, irqentry.c, irqentry.json

The probe copies a four-instruction vector (`r1 = tcount; r2 = r5; rti; nop`, assembled as 48-bit
words in `seg_int_code`) into the internal vector table (block 0 starts at normal-word 0x8C000) as
vectors 4 (TMZHI) and 38 (SFT0I), starts the core timer (MODE2.TIMEN) and counts instructions in
R5 (`r5 = r5 + 1`, one cycle each). Each case stores five words: R3 = TCOUNT read just before the
interrupt, R1 = TCOUNT read by the vector's first instruction, R2 = R5 at that instruction (the
instructions that completed before the vector), R5 at the end, R6 = TCOUNT at the end.
  A: software interrupt, `bit set irptl 0x10000000` followed by K = 0..7 adds.
  B: timer interrupt (TMZHI), TCOUNT loaded with P, TPERIOD huge so it fires once; adds from the
     timer start on (the expiry falls on a different instruction for each P).
  I: as B, but the core sits in IDLE when the timer expires.
"""
import json
import os
import sys

SFT0I_ADDR = 0x8C000 + 4 * 38
TMZHI_ADDR = 0x8C000 + 4 * 4
BIG = 0x7FFFFFFF
NADD = 40


def default_cases():
    return ([("A", k) for k in range(8)] + [("B", p) for p in range(10, 18)])


def build(cases):
    L = []
    e = lambda *ls: L.extend('    ' + l for l in ls)
    n = [0]

    def snap():
        for r in ('r3', 'r1', 'r2', 'r5', 'r6'):
            e('dm(_out + %d) = %s;' % (n[0], r))
            n[0] += 1

    def reset():
        e('r5 = 0;', 'r1 = 0;', 'r2 = 0;')

    names = []
    L += ['#include <asm_sprt.h>', '.extern _out;', '.section/pm seg_pmco;', '.global _probe;',
          '.global _probe_exit;', '_probe:']
    e('leaf_entry;', 'm8 = 1;', 'm9 = 1;')
    for dst in (SFT0I_ADDR, TMZHI_ADDR):
        e('i8 = 0x%X;' % dst, 'i9 = vecsrc;')
        for _ in range(4):
            e('px = pm(i9, m9);', 'pm(i8, m8) = px;')
    L += ['.global _probe_go;', '_probe_go:']
    e('bit set imask 0x10000010;', 'r0 = 0x%X;' % BIG, 'tperiod = r0;')
    for kind, p in cases:
        names.append('%s %d' % (kind, p))
        reset()
        if kind == 'R':   # TCOUNT sampled on 5 consecutive cycles around an expiry; the interrupt is masked
            e('bit clr imask 0x10;', 'r7 = 6;', 'tperiod = r7;', 'tcount = r7;', 'bit set mode2 0x20;')
            e(*['nop;'] * p)
            e('r3 = tcount;', 'r1 = tcount;', 'r2 = tcount;', 'r5 = tcount;', 'r6 = tcount;', 'bit clr mode2 0x20;',
              'bit clr irptl 0x10;', 'bit set imask 0x10;', 'r7 = 0x%X;' % BIG, 'tperiod = r7;')
            snap()
            continue
        if kind == 'A':
            e('tcount = r0;', 'bit set mode2 0x20;', 'nop;', 'nop;', 'r3 = tcount;', 'bit set irptl 0x10000000;')
            e(*['r5 = r5 + 1;'] * p)
            e(*['nop;'] * 12)
        else:
            e('r7 = %d;' % p, 'tcount = r7;', 'bit set mode2 0x20;', 'r3 = tcount;')
            if kind in 'IJK':
                e(*['nop;'] * 'IJK'.index(kind))
                e('idle;')
            e(*['r5 = r5 + 1;'] * NADD)
        e('r6 = tcount;', 'bit clr mode2 0x20;')
        snap()
    e('r0 = 0xD0E5;', 'dm(_out + %d) = r0;' % n[0])
    L += ['_probe_exit:', '    leaf_exit;', '._probe.end:', '',
          '.section/code/nw seg_int_code;', '.global vecsrc;', 'vecsrc:',
          '    r1 = tcount;', '    r2 = r5;', '    rti;', '    nop;']
    return L, n[0] + 1, names


def main(out, cases=None):
    L, nout, names = build(cases or default_cases())
    os.makedirs(out, exist_ok=True)
    open(os.path.join(out, 'irqentry.asm'), 'w').write('\n'.join(L) + '\n')
    open(os.path.join(out, 'irqentry.c'), 'w').write(
        '#define NOUT %d\nextern void probe(unsigned *out);\nunsigned out[NOUT];\n'
        'int main(void) { probe(out); return 0; }\n' % nout)
    json.dump({'words_per_case': 5, 'cases': names}, open(os.path.join(out, 'irqentry.json'), 'w'))
    print(nout, 'words')


if __name__ == '__main__':
    seq = [(t[0], int(t[1:])) for t in sys.argv[2:]]   # optional case list such as A3 B12 I10
    main(sys.argv[1], seq)
