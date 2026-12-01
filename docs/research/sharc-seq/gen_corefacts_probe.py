"""Core facts probe (ns4-1m9v): MODE1.SRCU swap, FADDR/DADDR/PC reads, SIMD STKYy pairing, PC stack overflow.

usage: python gen_corefacts_probe.py <outdir> facts|ovf   -> <outdir>/<mode>.asm, <mode>.c, <mode>.json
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


if __name__ == '__main__':
    {'facts': facts, 'ovf': ovf, 'ovf2': ovf2}[sys.argv[2]]()
