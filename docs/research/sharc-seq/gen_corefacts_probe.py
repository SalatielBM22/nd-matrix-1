"""Core facts probe (ns4-1m9v): MODE1.SRCU swap, FADDR/DADDR/PC reads, SIMD STKYy pairing, PC stack overflow.

usage: python gen_corefacts_probe.py <outdir> facts|ovf|ovf2|ovf3|ovf4|ovf5|ovf6|vec   -> <outdir>/<mode>.asm, <mode>.c, <mode>.json
Build: cc21k -proc ADSP-21489|ADSP-21571 -si-revision any -g -O0 -o x.dxe x.asm x.c
Run:   python sim_run.py x.dxe --count N --exit _probe_exit [--target 21571]
"""
import json
import os
import sys

PEYEN = '0x200000'
MR_NAMES = ['mr0f', 'mr1f', 'mr2f', 'mr0b', 'mr1b', 'mr2b']


PLUS = '--plus' in sys.argv
PROBE = 'probe.' if PLUS else '_probe'


class Gen(object):
    def __init__(self):
        self.asm = ['#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;', '.var _out[160];',
                    '.section/pm seg_pmco;', '.global %s;' % PROBE, '.global _probe_exit;', PROBE + ':',
                    '    leaf_entry;']
        if PLUS:
            self.asm.append('_restart:')
        self.names = []

    def emit(self, *lines):
        self.asm += ['    ' + l for l in lines]

    def store(self, reg, name):
        self.emit('dm(_out + %d) = %s;' % (len(self.names), reg))
        self.names.append(name)

    def label(self, l):
        self.asm.append(l + ':')

    def finish(self, outdir, mode):
        n = len(self.names) + 1
        self.emit('r0 = 0xD0E5;', 'dm(_out + %d) = r0;' % len(self.names))
        if PLUS:   # the debugger cannot set the PC on the SHARC+ simulator: the exit breakpoint is followed by a restart
            self.asm += ['_probe_exit:', '    nop;', '    jump _restart;', '    nop;', '    nop;']
        else:
            self.asm.append('_probe_exit:')
        self.asm += ['    leaf_exit;', '.probe..end:' if PLUS else '._probe.end:']
        os.makedirs(outdir, exist_ok=True)
        open(os.path.join(outdir, mode + '.asm'), 'w').write('\n'.join(self.asm) + '\n')
        open(os.path.join(outdir, mode + '.c'), 'w').write(
            '#define NOUT %d\nextern void probe(unsigned *out);\nunsigned out[NOUT];\nvolatile unsigned done;\n'
            'int main(void) { probe(out); done = 0xD0E5; return 0; }\n' % n)
        json.dump(dict(n_words=n, names=self.names), open(os.path.join(outdir, mode + '.json'), 'w'))
        print(n)


def snap_mr(g, tag):
    for m in MR_NAMES:
        g.emit('r0 = %s;' % m)
        g.store('r0', 'srcu.%s.%s' % (tag, m))


def facts():
    g = Gen()
    # (1) SRCU: MRF and MRB hold distinct values; which file does a multiply write with SRCU set?
    g.emit('r1 = 0x40000000;', 'r2 = 0x00000003;')
    pre = ['r0 = 0x11111111;', 'mr0f = r0;', 'r0 = 0x22222222;', 'mr1f = r0;', 'r0 = 0x33;', 'mr2f = r0;',
           'r0 = 0x44444444;', 'mr0b = r0;', 'r0 = 0x55555555;', 'mr1b = r0;', 'r0 = 0x66;', 'mr2b = r0;']
    on, off = 'bit set mode1 0x4;', 'bit clr mode1 0x4;'
    for tag, ops in (('a_mrf', ['mrf = mrf + r1 * r2 (ssf);']), ('b_mrb', ['mrb = mrb + r1 * r2 (ssf);']),
                     ('c_rmrf', ['r4 = mrf + r1 * r2 (ssf);']), ('d_plain', ['mrf = r1 * r2 (ssf);'])):
        g.emit(off, *pre)
        g.emit(*ops)
        snap_mr(g, tag + '_off')
        g.emit(off, *pre)
        g.emit(on, *ops)
        snap_mr(g, tag + '_on')
        if tag == 'c_rmrf':
            g.store('r4', 'srcu.c_rmrf_on.r4')
        g.emit(off)
    g.emit(off, on, *pre)
    snap_mr(g, 'e_preset_on')
    g.emit(off)
    snap_mr(g, 'e_preset_back')
    # SRCU toggle latency: K nops between the toggle and the multiply, then a read of MR0F right away
    for k in range(4):
        g.emit(off, 'nop;', 'nop;', 'nop;', *pre)
        g.emit(on, *(['nop;'] * k))
        g.emit('mrf = mrf + r1 * r2 (ssf);', 'nop;', 'nop;', 'nop;')
        g.emit('r0 = mr0f;')
        g.store('r0', 'srcu.lat%d.mr0f' % k)
        g.emit('r0 = mr0b;')
        g.store('r0', 'srcu.lat%d.mr0b' % k)
        g.emit(off, 'nop;', 'nop;', 'nop;')
    # read of MR0F straight after the toggle (no multiply): which file is named?
    for k in range(4):
        g.emit(off, 'nop;', 'nop;', 'nop;', *pre)
        g.emit(on, *(['nop;'] * k))
        g.emit('r0 = mr0f;')
        g.store('r0', 'srcu.rd%d.mr0f' % k)
        g.emit(off, 'nop;', 'nop;', 'nop;')
    # (3) FADDR / DADDR / PC reads at known addresses
    for k in range(3):
        g.label('rd%d' % k)
        g.emit('r0 = faddr;')
        g.store('r0', 'addr.%d.faddr' % k)
        g.emit('r0 = daddr;')
        g.store('r0', 'addr.%d.daddr' % k)
        g.emit('r0 = pc;')
        g.store('r0', 'addr.%d.pc' % k)
        g.emit('r0 = rd%d;' % k)
        g.store('r0', 'addr.%d.label' % k)
    g.label('rdn')
    g.emit('r0 = faddr;', 'r1 = daddr;', 'r2 = pc;', 'r3 = rdn;')
    for r, nme in (('r0', 'n.faddr'), ('r1', 'n.daddr'), ('r2', 'n.pc'), ('r3', 'n.label')):
        g.store(r, 'addr.' + nme)
    g.emit('jump rdj (db);', 'r0 = faddr;', 'r1 = daddr;')
    g.label('rdj')
    g.store('r0', 'addr.db.faddr')
    g.store('r1', 'addr.db.daddr')
    g.emit('r0 = rdj;')
    g.store('r0', 'addr.db.label')
    # (4) SIMD STKY pairing. PEx value in r, PEy value in s; STKYx and STKYy start at distinct values.
    g.emit('bit clr mode1 %s;' % PEYEN, 'r1 = 0x41;', 'stky = r1;', 'r0 = stky;')
    g.store('r0', 'stky.base_x')
    g.emit('r3 = 0x1;', 's3 = 0x4;')
    g.emit('bit set mode1 %s;' % PEYEN, 'nop;', 'nop;')
    g.emit('stky = r3;')
    g.emit('bit clr mode1 %s;' % PEYEN, 'nop;')
    g.emit('r0 = stky;')
    g.store('r0', 'stky.write_r3.stkyx')
    g.emit('r0 = stkyy;')
    g.store('r0', 'stky.write_r3.stkyy')
    g.emit('r0 = 0x20;', 'stky = r0;', 'bit set mode1 %s;' % PEYEN, 'nop;', 'nop;')
    g.emit('r5 = stky;', 'r7 = 0xAAAA;', 's7 = 0xBBBB;')
    g.emit('s6 = stky;')
    g.emit('bit clr mode1 %s;' % PEYEN, 'nop;')
    g.emit('r0 = s5;')
    g.store('r0', 'stky.read_r5.s5')
    g.store('r5', 'stky.read_r5.r5')
    g.emit('r0 = s6;')
    g.store('r0', 'stky.read_s6.s6')
    g.emit('r0 = r6;')
    g.store('r0', 'stky.read_s6.r6')
    g.emit('r0 = stkyy;')
    g.store('r0', 'stky.read_r5.stkyy')
    g.finish(sys.argv[1], 'facts')


def ovf():
    g = Gen()
    for i in range(33):
        g.emit('push pcstk;')
        g.emit('r0 = pcstkp;')
        g.store('r0', 'ovf.pcstkp.%d' % i)
    g.emit('r0 = stky;')
    g.store('r0', 'ovf.stky')
    g.emit(*['pop pcstk;'] * 33)
    g.emit('r0 = pcstkp;')
    g.store('r0', 'ovf.pcstkp.after')
    g.finish(sys.argv[1], 'ovf')


def ovf2():
    """33 nested CALLs: which return addresses does the stack keep, in which order do they pop?"""
    g = Gen()
    depth = 33
    g.emit('jump start;')
    for i in range(depth):
        g.label('chain%d' % i)
        g.emit('call chain%d;' % (i + 1))
        g.label('ret%d' % i)
        g.emit('rts;')
    g.label('chain%d' % depth)
    g.emit('r0 = pcstkp;')
    g.store('r0', 'ovf2.pcstkp')
    g.emit('r0 = stky;')
    g.store('r0', 'ovf2.stky')
    for j in range(depth + 1):
        g.emit('r0 = pcstk;')
        g.store('r0', 'ovf2.pop%d' % j)
        g.emit('pop pcstk;')
    g.emit('r0 = pcstkp;')
    g.store('r0', 'ovf2.pcstkp_after')
    g.emit('jump done;')
    g.label('start')
    g.emit('call chain0;')
    g.label('done')
    for i in range(depth):
        g.emit('r0 = ret%d;' % i)
        g.store('r0', 'ovf2.ret%d' % i)
    g.finish(sys.argv[1], 'ovf2')


def ovf3():
    """SOVFI latch and RTS flow around a PC stack overflow (bean ns4-1m9v follow-up).

    34 nested CALLs (`chain0` .. `chain34`; the stack holds 30). At every level from 27 up the
    probe stores IRPTL, STKY, PCSTKP and IMASK, then clears the SOVFI latch (`bit clr irptl 0xFFFF`)
    so the next level shows a fresh latch (every bit below 16: SOVFI turned out to be bit 7 of IRPTL on the SHARC+ simulator, see ovf4). Then 35 `RTS` unwind the chain: each `retN` appends N to
    a log, so the log shows where the lost return addresses send the program.
    """
    g = Gen()
    depth = 34
    first = 27
    g.emit('jump start;')
    for i in range(depth + 1):
        g.label('chain%d' % i)
        if i >= first:
            g.emit('r0 = irptl;')
            g.store('r0', 'ovf3.l%d.irptl' % i)
            g.emit('r0 = stky;')
            g.store('r0', 'ovf3.l%d.stky' % i)
            g.emit('r0 = pcstkp;')
            g.store('r0', 'ovf3.l%d.pcstkp' % i)
            g.emit('r0 = imask;')
            g.store('r0', 'ovf3.l%d.imask' % i)
            g.emit('bit clr irptl 0xFFFF;')
        if i < depth:
            g.emit('call chain%d;' % (i + 1))
        g.label('ret%d' % i)
        g.emit('r0 = %d;' % i, 'dm(i4, m5) = r0;')
        g.emit('rts;')
    g.label('start')
    g.emit('m5 = 1;', 'i4 = _out + %d;' % (4 * (depth + 1 - first) + 3), 'call chain0;')
    g.label('done')
    g.emit('r0 = pcstkp;')
    g.store('r0', 'ovf3.after.pcstkp')
    g.emit('r0 = irptl;')
    g.store('r0', 'ovf3.after.irptl')
    g.emit('r0 = stky;')
    g.store('r0', 'ovf3.after.stky')
    g.names += ['ovf3.log%d' % k for k in range(depth + 1)]
    g.finish(sys.argv[1], 'ovf3')


def ovf4():
    """Which IRPTL bit does SOVFI latch, and how is it cleared? Baseline reads, status stack
    overflow (17 `push sts`), then three ways to clear the latch (`bit clr irptl 0x80`,
    `irptl = 0`, `bit clr irptl 0xFFFFFFFF`), each followed by a read. Every read stores IRPTL
    and STKY. (A SOVFI latch could not be cleared by `bit clr irptl`: see the result file.)"""
    g = Gen()

    def rd(tag):
        g.emit('r0 = irptl;')
        g.store('r0', 'ovf4.%s.irptl' % tag)
        g.emit('r0 = stky;')
        g.store('r0', 'ovf4.%s.stky' % tag)

    rd('base0')
    g.emit(*['nop;'] * 40)
    rd('base1')
    g.emit(*['push sts;'] * 17)
    rd('sts17')
    g.emit('bit clr irptl 0x80;', 'nop;', 'nop;')
    rd('clr_bit80')
    g.emit('bit clr irptl 0xFFFFFFFF;', 'nop;', 'nop;')
    rd('clr_bitall')
    g.emit('r0 = 0;', 'irptl = r0;', 'nop;', 'nop;')
    rd('clr_write0')
    g.emit(*['pop sts;'] * 17)
    g.finish(sys.argv[1], 'ovf4')


ISR_C = """#include <stdint.h>
#include <stdbool.h>
#include <services/int/adi_int.h>
#define NOUT %d
extern void probe(unsigned *out);
unsigned out[NOUT];
volatile unsigned done;
volatile unsigned isr_count;
static void h(uint32_t iid, void *arg) { isr_count++; }
int main(void) { adi_int_InstallHandler(ADI_CID_SOVFI, h, 0, true); probe(out); done = 0xD0E5; return 0; }
"""


def ovf5():
    """SOVFI handler count (installed through the C runtime's `interrupt()`, SOVFI unmasked).
    `chainK` stores `_isr_count` (the handler increments it) and PCSTKP after four NOPs, so the
    latch has time to be taken. 34 nested CALLs, then the 35 RTS unwind logs which `retN` ran."""
    g = Gen()
    depth = 34
    g.asm.insert(3, '.extern isr_count.;')   # the C file's variable (SHARC+ C symbols end in a dot)
    g.emit('jump start;')
    for i in range(depth + 1):
        g.label('chain%d' % i)
        g.emit('nop;', 'nop;', 'nop;', 'nop;')
        g.emit('r0 = dm(isr_count.);')
        g.store('r0', 'ovf5.l%d.isr' % i)
        g.emit('r0 = pcstkp;')
        g.store('r0', 'ovf5.l%d.pcstkp' % i)
        g.emit('r0 = irptl;')
        g.store('r0', 'ovf5.l%d.irptl' % i)
        if i < depth:
            g.emit('call chain%d;' % (i + 1))
        g.label('ret%d' % i)
        g.emit('r0 = %d;' % i, 'dm(i4, m5) = r0;')
        g.emit('rts;')
    g.label('start')
    g.emit('m5 = 1;', 'i4 = _out + %d;' % (3 * (depth + 1) + 3), 'call chain0;')
    g.label('done')
    g.emit('nop;', 'nop;', 'nop;', 'nop;')
    g.emit('r0 = dm(isr_count.);')
    g.store('r0', 'ovf5.after.isr')
    g.emit('r0 = pcstkp;')
    g.store('r0', 'ovf5.after.pcstkp')
    g.emit('r0 = stky;')
    g.store('r0', 'ovf5.after.stky')
    g.names += ['ovf5.log%d' % k for k in range(depth + 1)]
    g.finish(sys.argv[1], 'ovf5')
    open(os.path.join(sys.argv[1], 'ovf5.c'), 'w').write(ISR_C % (len(g.names) + 1))


def ovf6():
    """Does a PC stack overflow (31st push) latch SOVFI again? `PUSH PCSTK` with SOVFI masked;
    after each step IRPTL, STKY and PCSTKP are stored. The latch is cleared with `bit clr irptl 0x80`
    (works only while the stack is not full: ovf4 shows it does not clear while the status stack
    is overflowed, so clearing happens after popping)."""
    g = Gen()

    def rd(tag):
        g.emit('nop;', 'nop;', 'nop;', 'nop;')
        for reg, nme in (('irptl', 'irptl'), ('stky', 'stky'), ('pcstkp', 'pcstkp')):
            g.emit('r0 = %s;' % reg)
            g.store('r0', 'ovf6.%s.%s' % (tag, nme))

    def clear():
        g.emit('bit clr irptl 0x80;')

    rd('base')
    g.emit(*['push pcstk;'] * 29)
    rd('push29')
    g.emit('push pcstk;')
    rd('push30')
    clear()
    rd('push30_clr')            # cleared while full?
    g.emit('push pcstk;')
    rd('push31')                # first overflowing push after the clear
    g.emit('push pcstk;')
    rd('push32')
    g.emit(*['pop pcstk;'] * 40)   # empties (extra pops past empty)
    rd('popped')
    clear()
    rd('popped_clr')            # cleared while empty?
    g.emit(*['push pcstk;'] * 30)
    rd('refill30')              # re-latches on becoming full again?
    clear()
    g.emit('pop pcstk;')
    clear()
    rd('pop1_clr')
    g.emit('push pcstk;')
    rd('refill30b')
    g.emit('pop pcstk;')
    clear()
    g.emit('push pcstk;', 'push pcstk;')   # 31st push
    rd('over31_after_pop_clr')
    g.emit(*['pop pcstk;'] * 40)
    g.finish(sys.argv[1], 'ovf6')


def vec():
    """Which IRPTL bit does each interrupt source latch? (`--plus`, ns4-zjtq). Interrupts are off
    (MODE1.IRPTEN cleared, IMASK 0) so nothing is taken. Steps: (1) software `bit set irptl` of
    every bit 2..31 (bits 0 and 1, EMUI and RSTI, are left alone); (2) the core timer expiring
    (TMZHI, TMZLI); (3) a wrap of circular buffer I7 and I15 (CB7I, CB15I); (4) fixed overflow,
    float overflow, float underflow and float invalid (FIXI, FLTOI, FLTUI, FLTII). After each step
    IRPTL and STKY are stored, then both are cleared."""
    g = Gen()
    g.asm.insert(3, '.var cbuf7[4];')
    g.asm.insert(3, '.var cbuf15[4];')

    def rd(tag):
        g.emit('nop;', 'nop;', 'nop;', 'nop;', 'nop;', 'nop;')
        g.emit('r0 = irptl;')
        g.store('r0', 'vec.%s.irptl' % tag)
        g.emit('r0 = stky;')
        g.store('r0', 'vec.%s.stky' % tag)

    def clear():
        g.emit('r0 = 0;', 'stky = r0;', 'bit clr irptl 0xFFFFFFFC;', 'nop;', 'nop;')

    g.emit('bit clr mode1 0x1000;', 'r0 = 0;', 'imask = r0;', 'nop;', 'nop;')
    clear()
    rd('base')
    for b in range(2, 32):
        g.emit('bit set irptl 0x%X;' % (1 << b))
        rd('sw%d' % b)
        clear()
    # core timer
    g.emit('r0 = 8;', 'tperiod = r0;', 'tcount = r0;', 'bit set mode2 0x20;')
    g.emit(*['nop;'] * 24)
    g.emit('bit clr mode2 0x20;')
    rd('timer')
    clear()
    # circular buffers
    g.emit('bit set mode1 0x1000000;')
    for n, ireg, breg, lreg, mreg, buf in ((7, 'i7', 'b7', 'l7', 'm7', 'cbuf7'), (15, 'i15', 'b15', 'l15', 'm15', 'cbuf15')):
        g.emit('%s = %s;' % (breg, buf), '%s = %s;' % (ireg, buf), '%s = 4;' % lreg, '%s = 1;' % mreg)
        g.emit('modify(%s, %s);' % (ireg, mreg))
        rd('cb%d_inside' % n)
        clear()
        g.emit('%s = 5;' % mreg, 'modify(%s, %s);' % (ireg, mreg))
        rd('cb%d_wrap' % n)
        clear()
    # arithmetic exceptions
    for tag, pre, op in (
        ('fixi', 'r0 = 0x7FFFFFFF;', 'r1 = r0 + r0;'),
        ('fltoi', 'r0 = 0x7F000000;', 'f1 = f0 + f0;'),
        ('fltui_mul', 'r0 = 0x00800000;', 'f1 = f0 * f0;'),
        ('fltii', 'r0 = 0x7FFFFFFF;', 'f1 = f0 + f0;'),
    ):
        g.emit(pre, op)
        rd(tag)
        clear()
    g.finish(sys.argv[1], 'vec')


if __name__ == '__main__':
    {'facts': facts, 'ovf': ovf, 'ovf2': ovf2, 'ovf3': ovf3, 'ovf4': ovf4, 'ovf5': ovf5, 'ovf6': ovf6, 'vec': vec}[sys.argv[2]]()
