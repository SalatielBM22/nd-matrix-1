"""Cycle-cost probe (EMUCLK deltas) for the ADSP-21489 and ADSP-21571 simulators.

usage: python gen_cycle_probe.py <outdir> [--plus]  -> <outdir>/cycle.asm, cycle.c, cycle.json
(--plus: ADSP-2157x build, C symbol `probe.`, restart loop for the cycle-accurate simulator)
Each case reads EMUCLK, runs a short instruction sequence and reads EMUCLK again; the stored word is
the difference, which includes the cost of the second EMUCLK read itself (1 cycle). Every case runs
twice (the second pass shows any first-run or cache effect). The model counts 1 cycle per
instruction (`timer.rs`); the simulator does not.

Cases are `(name, instructions)` or `(name, instructions, targets)` with `targets` in {'both', 'old',
'plus'}. The stall-category cases (`cat ...`) aim at one of the 25 categories the ADSP-21571
cycle-accurate model names (`../sharc-stall-probes.md`).
"""
import json
import os
import sys

IOP_OLD = '0x30024'     # ADSP-21489 SYSCTL (IOP register, dm(addr), def21489.h)
IOP_PLUS = '0x30024'    # ADSP-2157x CMMR_SYSCTL (core memory-mapped register)
L2_PLUS = '0x20004000'  # ADSP-2157x L2 SRAM data address (external to the core: reads/writes checked in probe_p1_l2.py)

# (name, instructions); `%d` is replaced by a unique number so labels do not clash. Labels use the
# prefix `lb_` because L1, A1, F1, M1 are register names. `%IOP%` and `%L2%` are target specific.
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
    # --- stall categories (PR stall-probes) ---
    ('cat astat: comp then astat read', ['r1 = 0;', 'comp(r1, r1);', 'r2 = astat;']),
    ('cat astat: alu then astat read', ['r1 = r2 + r3;', 'r4 = astat;']),
    ('cat sysreg read: mode1', ['r4 = mode1;']),
    ('cat sysreg read: ustat1', ['r4 = ustat1;']),
    ('cat sreg change: ustat1 write then read', ['r4 = ustat1;', 'ustat1 = r4;', 'r5 = ustat1;']),
    ('cat sreg change: mode2 write then nop', ['r4 = mode2;', 'mode2 = r4;', 'nop;']),
    ('cat mode: bit set mode1 then alu', ['bit set ustat2 0x1;', 'r5 = r6 + r7;']),
    ('cat dag load: i2 then dm read', ['i2 = _scr;', 'r2 = dm(0, i2);']),
    ('cat dag load: m2 then dm read', ['m2 = 0;', 'r2 = dm(i0, m2);']),
    ('cat dag load: i2 reg move then dm read', ['r1 = _scr;', 'i2 = r1;', 'r2 = dm(0, i2);']),
    ('cat compute forward: alu then dm store', ['r1 = r2 + r3;', 'dm(0, i0) = r1;']),
    ('cat compute forward: alu then alu', ['r1 = r2 + r3;', 'r4 = r1 + r5;']),
    ('cat mul input: load then multiply', ['r1 = dm(0, i0);', 'r4 = r1 * r5 (ssf);']),
    ('cat mul input: alu then multiply', ['r1 = r2 + r3;', 'r4 = r1 * r5 (ssf);']),
    ('cat mul input: multiply then mr read', ['mrf = r1 * r2 (ssf);', 'r3 = mr1f;']),
    ('cat float mul fixed: fmul then mul', ['f1 = f2 * f3;', 'r4 = r1 * r5 (ssf);']),
    ('cat cond store load: store then load', ['r1 = 0;', 'comp(r1, r1);', 'if eq dm(0, i0) = r1;', 'r2 = dm(0, i0);']),
    ('cat cond store load: store then nop then load', ['r1 = 0;', 'comp(r1, r1);', 'if eq dm(0, i0) = r1;', 'nop;', 'r2 = dm(0, i0);']),
    ('cat iop read', ['r1 = dm(%IOP%);'], 'both'),
    ('cat iop write', ['r1 = dm(%IOP%);', 'dm(%IOP%) = r1;'], 'both'),
    ('cat external memory: l2 read', ['r1 = dm(%L2%);'], 'plus'),
    ('cat external memory: l2 write', ['dm(%L2%) = r1;'], 'plus'),
    ('cat flag: flag0_in jump', ['if flag0_in jump lb_J%d;', 'nop;', 'lb_J%d: nop;']),
    ('cat flag: flags write then flag jump', ['r1 = flags;', 'flags = r1;', 'if flag0_in jump lb_J%d;', 'nop;', 'lb_J%d: nop;']),
    ('cat jump inside loop', ['lcntr = 4, do lb_M%d until lce;', 'jump lb_I%d;', 'lb_I%d: nop;', 'lb_M%d: nop;']),
    ('cat jump loop abort', ['lcntr = 4, do lb_M%d until lce;', 'jump lb_O%d;', 'nop;', 'lb_M%d: nop;', 'lb_O%d: pop loop, pop pcstk;']),
    ('cat conditional branch: if eq jump (db) taken', ['r1 = 0;', 'comp(r1, r1);', 'if eq jump lb_J%d (db);', 'nop;', 'nop;', 'lb_J%d: nop;']),
    ('cat pc stack pop: pop pcstk', ['call lb_F%d;', 'lb_F%d: pop pcstk;']),
    ('cat pc stack pop: rts right after call', ['call lb_F%d;', 'jump lb_A%d;', 'lb_F%d: nop;', 'rts;', 'lb_A%d: nop;']),
    ('cat rti', ['call lb_F%d;', 'jump lb_A%d;', 'lb_F%d: rti;', 'lb_A%d: nop;']),
    ('cat multi-cycle: shift immediate', ['r1 = r2 + r3;', 'r4 = lshift r1 by 3;']),
    ('cat multi-cycle: bset', ['r4 = bset r1 by 2;']),
    ('cat multi-cycle: fix', ['r4 = fix f1;']),
    ('cat bubble: dm write then read', ['dm(0, i0) = r1;', 'r2 = dm(0, i0);']),
    ('cat bubble: dm read then dm write', ['r1 = dm(0, i0);', 'dm(0, i0) = r2;']),
    ('cat btb: jump to far label', ['jump lb_J%d;', 'nop;', 'nop;', 'nop;', 'nop;', 'nop;', 'nop;', 'nop;', 'nop;', 'lb_J%d: nop;']),
    ('cat lr: pcstk read', ['r1 = pcstk;']),
    ('cat lr: lcntr read', ['r1 = lcntr;']),
    ('cat slsi: idle none (dm write x3)', ['dm(0, i0) = r1;', 'dm(0, i0) = r1;', 'dm(0, i0) = r1;']),
    ('cat dpfp: fadd', ['f1 = f2 + f3;']),
    ('cat dm write x2', ['dm(0, i0) = r1;', 'dm(0, i0) = r2;']),
]


def selected(plus):
    out = []
    for c in CASES:
        targets = c[2] if len(c) > 2 else 'both'
        if targets == 'both' or targets == ('plus' if plus else 'old'):
            out.append((c[0], c[1]))
    # stack-manipulating cases last: on the SHARC+ core they leave state that breaks later cases of the 2nd pass
    last = ('cat jump loop abort', 'cat pc stack pop: pop pcstk', 'cat rti')
    return [c for c in out if c[0] not in last] + [c for c in out if c[0] in last]


def main(outdir, plus=False):
    cases = selected(plus)
    iop, l2 = (IOP_PLUS, L2_PLUS) if plus else (IOP_OLD, None)
    probe = 'probe.' if plus else '_probe'
    n = 2 * len(cases) + 1
    asm = ['/* cycle-cost probe */', '#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;', '.var _out[%d];' % n, '.global _scr;', '.var _scr[8];',
           '.section/pm seg_pmco;', '.global %s;' % probe, '.global _probe_exit;',
           '%s:' % probe, '    leaf_entry;', '    i0 = _scr;', '    i8 = _scr;', '    m0 = 0;', '    m8 = 0;', '    l0 = 0;', '    l8 = 0;']
    if plus:
        asm.append('_restart:')
    names = []
    # the whole case list is one subroutine called twice, so the second pass runs the SAME code warm
    # (first-touch instruction fetch costs show up only in the first pass); results go through i1/m1
    asm += ['    i1 = _out;', '    m1 = 1;', '    call lb_BODY;', '    call lb_BODY;', '    jump lb_DONE;', '    nop;', '    nop;', 'lb_BODY:']
    for i, (name, ins) in enumerate(cases):
        asm.append('    r10 = emuclk;')
        for l in ins:
            l = l.replace('%d', str(i)).replace('%IOP%', iop)
            if l2:
                l = l.replace('%L2%', l2)
            asm.append('    ' + l)
        asm += ['    r11 = emuclk;', '    r11 = r11 - r10;', '    dm(i1, m1) = r11;']
    asm += ['    rts;', 'lb_DONE:']
    names = [c[0] for c in cases] + [c[0] + ' #2' for c in cases]
    asm += ['    r0 = 0xD0E5;', '    dm(_out + %d) = r0;' % len(names)]
    if plus:   # the debugger cannot set PC on the SHARC+ simulator: the exit breakpoint is followed by a restart
        asm += ['_probe_exit:', '    nop;', '    jump _restart;', '    nop;', '    nop;']
    else:
        asm += ['_probe_exit:']
    asm += ['    leaf_exit;', ('.probe..end:' if plus else '._probe.end:')]
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, 'cycle.asm'), 'w').write('\n'.join(asm) + '\n')
    open(os.path.join(outdir, 'cycle.c'), 'w').write(
        'extern void probe(void);\nint main(void) { probe(); return 0; }\n')
    json.dump(dict(n_words=n, names=names), open(os.path.join(outdir, 'cycle.json'), 'w'))
    print(n)


if __name__ == '__main__':
    main(sys.argv[1], '--plus' in sys.argv[2:])
