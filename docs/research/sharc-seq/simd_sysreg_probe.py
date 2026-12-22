"""SIMD system-register forms on the SHARC+ simulator against the model (D1095 follow-up).

usage: python simd_sysreg_probe.py probe.dxe fixture.txt [--target 21489] --work DIR --easm PATH --elfdump PATH --census-run PATH

Each form is up to three instructions, assembled with the ADI assembler and run in the census probe
with `PEYEN` set and random registers. `USTAT` is not among the probed state words, so the forms
that write it read it back into a data register. `0xB3000..1` hold two known words. Prints the
words that differ, per form.
"""
import argparse
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))
import census_diff as cd  # noqa: E402

MODE1 = 0x00E10000           # PEYEN, BDCST1, BDCST9, RND32
PCEM = 1 << 22               # `STKY` bit the probe itself sets
DATA = 0xB3000               # clear of both probes' own tables
SETS = 6                     # random states per form

FORMS = [
    'stkyy=0x1;', 'stkyx=0x1;', 'astaty=0x55;', 'astatx=0x55;',
    'bit set stkyy 0x3f;', 'bit clr stkyy 0x3f;', 'bit tgl stkyy 0x3f;', 'bit tst stkyy 0x3f;',
    'bit set astaty 0x3f;', 'bit tst astaty 0x3f;',
    'stkyx=r3;', 'stkyy=r3;', 'astatx=r3;', 'astaty=r3;',
    'stkyx=dm(0xb3000);', 'stkyy=dm(0xb3000);', 'astatx=dm(0xb3000);', 'astaty=dm(0xb3000);',
    'r1=stkyx;', 'r1=stkyy;', 'r1=astatx;', 'r1=astaty;',
    'ustat1=r3; r1=ustat1; r2=ustat2;', 'ustat2=r3; r1=ustat1; r2=ustat2;',
    'ustat3=r3; r1=ustat3; r2=ustat4;', 'ustat1=0x5a5a0000; ustat3=ustat1; r1=ustat3;',
    'ustat1=dm(0xb3000); r1=ustat1; r2=ustat2;', 'ustat2=dm(0xb3000); r1=ustat1; r2=ustat2;',
    'ustat1=0x5a5a0000; dm(0xb3000)=ustat1; r1=dm(0xb3000);',
    'ustat1=0x5a5a0000; dm(0xb3000)=ustat1; r1=dm(0xb3001);',
    'ustat1=r3; ustat3=ustat1; r1=ustat3;', 'ustat1=r3; ustat3=ustat1; r2=ustat4;',
    'ustat1=i0; r1=ustat1; r2=ustat2;', 'astatx=i0;', 'astaty=i0;', 'stkyx=i0;', 'stkyy=i0;',
    'ustat1=r3; dm(0xb3000)=ustat1; r1=dm(0xb3000);',
    'ustat2=r3; dm(0xb3000)=ustat2; r1=dm(0xb3000);',
    'dm(0xb3000)=astatx; r1=dm(0xb3000);', 'dm(0xb3000)=astaty; r1=dm(0xb3000);',
    'dm(0xb3000)=stkyy; r1=dm(0xb3000);', 'astatx=astaty;', 'astaty=astatx;', 'stkyx=stkyy;',
    'stkyy=stkyx;', 'stkyx=astatx;', 'astatx=stkyy;', 'ustat1=astaty; r1=ustat1; r2=ustat2;',
]


def assemble(forms, work, easm, elfdump):
    """The parcels of each form, in order, as the ADI assembler encodes them."""
    lines = [i.strip() + ';' for form in forms for i in form.split(';') if i.strip()]
    source, obj = os.path.join(work, 'forms.asm'), os.path.join(work, 'forms.doj')
    open(source, 'w').write('.section/pm seg_pmco;\n' + '\n'.join(lines) + '\n')
    subprocess.check_call([easm, '-proc', 'ADSP-21571', '-si-revision', 'any', '-nwc', source, '-o', obj])
    dump = subprocess.check_output([elfdump, '-n', 'seg_pmco', obj], universal_newlines=True)
    return split_forms(forms, parse_dump(dump))


def parse_dump(dump):
    """The parcel strings of an `elfdump -n` listing, one per instruction."""
    return re.findall(r'^[0-9a-f]{8}\s+([0-9a-f]+)\s', dump, re.M)


def split_forms(forms, words):
    """`words` (one per instruction) joined back per form and padded with NOPs to 10 parcels."""
    out, k = [], 0
    for form in forms:
        n = len([i for i in form.split(';') if i.strip()])
        code = ''.join(words[k:k + n]).upper()
        out.append(code + '0001' * (10 - len(code) // 4))
        k += n
    return out


def differing(names, sim, model):
    """Names of the state words that differ, `PCEM` aside."""
    out = []
    for name, p, q in zip(names, sim.split(), model.split()):
        a, b = int(p, 16), int(q, 16)
        if name.startswith('stky'):
            a, b = a | PCEM, b | PCEM
        if a != b:
            out.append('%s sim %08X model %08X' % (name, a, b))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('dxe')
    ap.add_argument('fixture')
    ap.add_argument('--target', default='21571', choices=('21489', '21571'))
    for flag in ('--work', '--easm', '--elfdump', '--census-run'):
        ap.add_argument(flag, required=True)
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    names = cd.layout()
    syms = {row.split()[1]: int(row.split()[2], 16) for row in open(a.fixture) if row.startswith('sym ')}
    rnd = random.Random(7)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    lines = ['plus'] if a.target == '21571' else []
    lines += ['scr ' + ' '.join('%08X' % w for w in scr), 'watch %x 2' % DATA]
    for code in assemble(FORMS, a.work, a.easm, a.elfdump):
        for _ in range(SETS):
            st = cd.make_state(rnd, syms['_scr'], MODE1)
            st[names.index('mode1')] = MODE1
            poke = ' | %x %08X %08X' % (DATA, rnd.getrandbits(32), rnd.getrandbits(32))
            lines.append(code + ' ' + ' '.join('%08X' % w for w in st) + poke)
    path = os.path.join(a.work, 'sysreg.txt')
    open(path, 'w').write('\n'.join(lines) + '\n')
    model = subprocess.check_output([os.path.abspath(a.census_run), a.fixture, path],
                                    universal_newlines=True).split('\n')
    out = path + '.sim'
    if os.path.exists(out):
        os.remove(out)
    batch = [sys.executable, os.path.join(HERE, 'sim_batch.py'), a.dxe, path, '--output', out]
    subprocess.check_call(batch + ['--target', a.target, '--case-timeout', '100000'])
    sim = open(out).read().split('\n')
    total = 0
    for k, form in enumerate(FORMS):
        rows = [differing(names, sim[n], model[n]) for n in range(k * SETS, (k + 1) * SETS)]
        bad = [r for r in rows if r]
        total += len(bad)
        print('%-60s %d/%d differ %s' % (form, len(bad), SETS, bad[0][:4] if bad else ''))
    print(len(FORMS) * SETS, 'cases,', total, 'differ')


if __name__ == '__main__':
    main()
