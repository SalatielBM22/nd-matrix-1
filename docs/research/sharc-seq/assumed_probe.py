"""Edge cases of the `ASSUMED` SHARC forms (bean ns4-llaa) on the SHARC+ simulator against the model.

usage: python assumed_probe.py cens21.dxe census21_fixture.txt --work DIR --easm PATH --elfdump PATH --census-run PATH [--group NAME ...]

The 21571 census (`sharc-plus-census.md`) runs the firmware instructions with random states. This
probe adds the values random states do not reach (ties, special floats, overflow, the empty
circular buffer) and the forms the images never use. Instructions are assembled with the ADI
assembler and poked into the census probe; differing state words are printed per form.
"""
import argparse
import collections
import os
import random
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import census_diff as cd  # noqa: E402
from simd_sysreg_probe import assemble, differing  # noqa: E402

SCALAR = 0x00010000          # RND32
EXT = 0                      # 40-bit rounding
SAT = 0x00012000             # RND32 + ALUSAT
SIMD = 0x00210000            # RND32 + PEYEN
SLOT21 = 0x1C0C20            # `_slot` of `census21_fixture.txt`
# the assembler leaves the loop offset to the linker: patched after assembly (both body
# instructions are 48 bits, so the last one is 6 parcels after the `DO`)
LADDR_LOOPS = ['lcntr=4, do lend until lce; r1=laddr; lend: nop;',
               'lcntr=4, do lend2 until lce; nop; lend2: r1=laddr;']
DATA = 0xB3000               # four known words, clear of the probe's own tables
FLOATS = [0, 0x80000000, 1, 0x80000001, 0x007FFFFF, 0x00800000, 0x3F800000, 0xBF800000,
          0x3F800001, 0x7F7FFFFF, 0xFF7FFFFF, 0x7F800000, 0xFF800000, 0x7FC00000, 0xFFC00000,
          0x7F800001, 0xFFFFFFFF, 0x7E800000, 0x40490FDB, 0x34000000]
INTS = [0, 1, 0xFFFFFFFF, 0x7FFFFFFF, 0x80000000, 0x80000001, 0x40000000, 0xC0000000,
        0x3FFFFFFF, 0x12345678]


def fpack_inputs():
    """Exponents around every threshold of the rule, with fractions at and next to the ties."""
    fracs = [0, 0x0007FF, 0x000800, 0x000801, 0x001800, 0x7FF800, 0x7FFFFF, 0x3FF800, 0x000FFF]
    out = []
    for e in (0, 1, 105, 108, 109, 110, 111, 115, 119, 120, 121, 122, 127, 134, 135, 136, 137, 200, 255):
        out += [(e << 23) | f for f in fracs]
    for e in range(110, 121):   # exact ties of the denormal range: the dropped bits are 100..0
        half = 1 << (132 - e)
        out += [(e << 23) | (f & 0x7FFFFF) for f in (half, 3 * half, 5 * half)]
    return out + [v | 0x80000000 for v in out[::7]]


def cases():
    """-> [(group, form, mode1, {state word: value}, data words or None)]"""
    out = []

    def add(group, form, mode, ov, data=None):
        out.append((group, form, mode, ov, data))

    for v in fpack_inputs():
        add('fpack', 'r1=fpack f0;', SCALAR, {'r0': v})
    for v in [0, 1, 0x7FF, 0x800, 0x3FFF, 0x4000, 0x7800, 0x7FFF, 0x8000, 0x87FF, 0xF800, 0xFFFF, 0x12345678]:
        add('funpack', 'f1=funpack r0;', SCALAR, {'r0': v})
    for mode in (SCALAR, EXT):
        for v in FLOATS:
            for form in ('f1=recips f0;', 'f1=rsqrts f0;', 'r1=mant f0;', 'r1=logb f0;'):
                add('floatmisc', form, mode, {'r0': v})
            for k in (0, 1, 0xFFFFFFFF, 127, 0xFFFFFF81, 255, 0x7FFFFFFF, 0x80000000):
                add('scalb', 'f1=scalb f0 by r2;', mode, {'r0': v, 'r2': k})
    for mode in (SCALAR, SAT):
        for a in INTS:
            for b in INTS:
                add('dualfix', 'r1=r2+r3, r4=r2-r3;', mode, {'r2': a, 'r3': b})
    for mode in (SCALAR, EXT):
        for a in FLOATS:
            for b in FLOATS[::3]:
                add('dualfloat', 'f1=f2+f3, f4=f2-f3;', mode, {'r2': a, 'r3': b})
    # 40-bit invalid result of the multiplier, read through PX
    for a, b in ((0x7F800000, 0), (0xFF800000, 0), (0x7F800000, 0x80000000), (0x7FC00000, 0x3F800000)):
        for half in ('px1', 'px2'):
            add('invalid40', 'f1=f2*f3; px=f1; r4=%s;' % half, EXT, {'r2': a, 'r3': b})
    # integer rounding formats and the plain MR clear (not in the images)
    for fmt in ('ssir', 'suir', 'usir', 'uuir'):
        for a in (3, 0x80000000, 0x7FFFFFFF, 0x00018000, 0xFFFFFFFF):
            add('mulint', 'mrf=r2*r3 (%s); r4=mr0f; r5=mr1f;' % fmt, SCALAR, {'r2': a, 'r3': 0x8001})
    for form in ('mrf=0;', 'mrb=0;'):
        for k in range(4):
            add('mrclear', form, SCALAR, {})
    # long-word accesses, scalar and SIMD
    for mode in (SCALAR, SIMD):
        for reg in ('r0', 'r1', 's0', 'r2', 'r3', 's2', 'ustat1', 'astatx', 'stkyx'):
            add('lw', '%s=dm(0xb3000) (lw);' % reg, mode, {}, True)
        for reg in ('r0', 'r1', 's0', 'r2', 'r3', 's2'):
            add('lw', 'dm(0xb3000)=%s (lw);' % reg, mode, {}, True)
    # MODIFY into another index, with the empty buffer [B, B) hit from both sides
    for dst, src, m, n in (('i7', 'i6', 'm3', 7), ('i15', 'i14', 'm11', 15)):
        for step in (4, 0, 0xFFFFFFFC):
            imm = step - (1 << 32) if step >> 31 else step
            for off in (-8, -4, 0, 4, 8):
                for length in (0, 16):
                    base = 0x1000
                    ov = {'i%d' % (n - 1): base, 'b%d' % n: (base + imm + off) & 0xFFFFFFFF,
                          'l%d' % n: length, 'b%d' % (n - 1): 0x200, 'l%d' % (n - 1): 0,
                          m: step, 'stky': 0, 'stkyy': 0}
                    add('modify', '%s=modify(%s,%d);' % (dst, src, imm), SCALAR, ov)
                    add('modify', '%s=modify(%s,%s);' % (dst, src, m), SCALAR, ov)
    # bit FIFO, undefined cases (not in the images)
    for length in (0, 1, 31, 32, 33, 63):
        head = 'bffwrp=0; '
        add('bitfifo', head + 'r1=bitext r2; r3=bffwrp;', SCALAR, {'r2': length})
        add('bitfifo', head + 'bitdep r4 by r2; r3=bffwrp;', SCALAR, {'r2': length, 'r4': 0x89ABCDEF})
    for value in (0, 63, 64, 65, 127):
        add('bitfifo', 'bffwrp=r2; r3=bffwrp;', SCALAR, {'r2': value})
    for fill in (0, 32, 56, 57, 60, 64):
        add('bitfifo', 'bffwrp=r2; bitdep r4 by 8; r3=bffwrp;', SCALAR, {'r2': fill, 'r4': 0x89ABCDEF})
        add('bitfifo', 'bffwrp=r2; r1=bitext 16; r3=bffwrp;', SCALAR, {'r2': fill})
    # RFRAME (not in the images): I7 = I6, I6 = DM(0, I6)
    for mode in (SCALAR, SIMD):
        add('rframe', 'rframe;', mode, {'i6': DATA}, True)
        # CJUMP (not in the images): R2 = I6, I6 = I7; the target is the parcel after the two delay slots (48 + 16 bits)
        add('cjump', 'cjump %#x (db); nop;' % (SLOT21 + 7), mode, {})
    # LADDR inside a counter loop (the images never read it); both loop entry and body count
    for loop in LADDR_LOOPS:
        add('laddr', loop, SCALAR, {})
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('dxe')
    ap.add_argument('fixture')
    for flag in ('--work', '--easm', '--elfdump', '--census-run'):
        ap.add_argument(flag, required=True)
    ap.add_argument('--group', nargs='*')
    ap.add_argument('--target', default='21571', choices=('21489', '21571'))
    ap.add_argument('--model-only', action='store_true', help='reuse the simulator output in --work')
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    names = cd.layout()
    syms = {row.split()[1]: int(row.split()[2], 16) for row in open(a.fixture) if row.startswith('sym ')}
    rnd = random.Random(7)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    todo = [c for c in cases() if not a.group or c[0] in a.group]
    forms = sorted({c[1] for c in todo})
    code = dict(zip(forms, assemble(forms, a.work, a.easm, a.elfdump)))
    for loop in LADDR_LOOPS:
        if loop in code:
            assert code[loop][6:12] == '800000', code[loop]
            code[loop] = code[loop][:6] + '800006' + code[loop][12:]
    long = [f for f in forms if len(code[f]) != 40]
    if long:
        sys.exit('forms longer than the probe slot: %s' % long)
    lines = (['plus'] if a.target == '21571' else []) + ['scr ' + ' '.join('%08X' % w for w in scr), 'watch %x 4' % DATA]
    for _group, form, mode, ov, data in todo:
        st = cd.make_state(rnd, syms['_scr'], mode)
        st[names.index('mode1')] = mode
        for key, value in ov.items():
            st[names.index(key)] = value
        line = code[form] + ' ' + ' '.join('%08X' % w for w in st)
        if data:
            line += ' | %x %s' % (DATA, ' '.join('%08X' % rnd.getrandbits(32) for _ in range(4)))
        lines.append(line)
    path = os.path.join(a.work, 'assumed.txt')
    open(path, 'w').write('\n'.join(lines) + '\n')
    model = subprocess.check_output([os.path.abspath(a.census_run), a.fixture, path],
                                    universal_newlines=True).split('\n')
    out = path + '.sim'
    if not a.model_only:
        if os.path.exists(out):
            os.remove(out)
        subprocess.check_call([sys.executable, os.path.join(HERE, 'sim_batch.py'), a.dxe, path,
                               '--output', out, '--target', a.target, '--case-timeout', '100000'])
    sim = open(out).read().split('\n')
    total, bad = collections.Counter(), collections.Counter()
    shown = collections.Counter()
    for k, (group, form, mode, ov, _data) in enumerate(todo):
        total[group] += 1
        diff = differing(names, sim[k], model[k]) if not sim[k].startswith('HALT') else ['HALT']
        if diff:
            bad[group] += 1
            if shown[group] < 6:
                shown[group] += 1
                inp = ' '.join('%s=%X' % kv for kv in ov.items() if kv[0] in ('r0', 'r2', 'r3', 'r4', 'b7', 'b15', 'l7', 'l15'))
                print('%s [%s] mode %X %s: %s' % (group, form, mode, inp, diff[:4]))
    for group in total:
        print('%-10s %d of %d differ' % (group, bad[group], total[group]))
    print('%d cases, %d differ' % (sum(total.values()), sum(bad.values())))


if __name__ == '__main__':
    main()
