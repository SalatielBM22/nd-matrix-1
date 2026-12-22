"""`MODE1`/`MODE2` write-readback and `PCSTK` entry bits on the SHARC+ simulator (bean ns4-jyvo).

usage: python mode_pcstk_probe.py probe.dxe fixture.txt --work DIR --easm PATH --elfdump PATH --census-run PATH [--only TEXT]

Every case is a short instruction sequence in the census probe's slot: a write of all ones or one
bit to `MODE1`, `MODE2` or a pushed `PCSTK` entry, read back; and `PCSTK` read at the top level
and after a `CALL`. Prints the simulator and the model word of every case. The interrupt entry and
`RTS` through an entry with high bits are in `pcstk_step_probe.py`.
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
import simd_sysreg_probe as sp  # noqa: E402

DATA = 0xB3000
ALL = 0xFFFFFFFF
BITS = [ALL, 0] + [1 << n for n in range(32)]
PCSTK_VALUES = [ALL, 0x123456] + [1 << n for n in range(23, 32)] + [0x3123456]
CALLS = [
    # the `CALL` target is the next line, so it must not be the last case of the section
    ('pcstk after call', 'call (pc, 3); r1=pcstk; pop pcstk;'),
    ('pcstk top level', 'r1=pcstk;'),
]


def forms():
    """`(label, assembly, r2)` of every case; `MODE1`/`MODE2` results are in `DM(DATA)`, `PCSTK` in R1."""
    out = [('mode2 at entry', 'dm(0xb3000)=mode2;', 0)]
    for reg in ('mode1', 'mode2'):
        out += [('%s=%08X' % (reg, v), '%s=0x%x; nop; dm(0xb3000)=%s; %s=0x0;' % (reg, v, reg, reg), 0)
                for v in BITS]
    out += [('pcstk=%08X' % v, 'push pcstk; pcstk=r2; r1=pcstk; pop pcstk;', v) for v in PCSTK_VALUES]
    return out + [(label, text, 0) for label, text in CALLS]


def parse_dump(dump):
    """One parcel string per instruction of a VISA `elfdump -n` listing."""
    return [m.replace(' ', '').upper()
            for m in re.findall(r'^[0-9a-f]{8}\s+((?:[0-9a-f]{4} ?)+)\s', dump, re.M)]


def assemble(texts, work, easm, elfdump):
    """The VISA parcels of each text, padded with NOPs to the 10-parcel slot."""
    lines = [i.strip() + ';' for text in texts for i in text.split(';') if i.strip()]
    source, obj = os.path.join(work, 'forms.asm'), os.path.join(work, 'forms.doj')
    open(source, 'w').write('.section/pm/sw seg_swco;\n' + '\n'.join(lines) + '\n')
    subprocess.check_call([easm, '-proc', 'ADSP-21571', '-si-revision', 'any', '-swc', source, '-o', obj])
    dump = subprocess.check_output([elfdump, '-n', 'seg_swco', obj], universal_newlines=True)
    return sp.split_forms(texts, parse_dump(dump))


def result(label, words, names):
    """The word a case reports: R1 for the `PCSTK` cases, the watched `DM(DATA)` word otherwise."""
    fields = words.split()
    if label.startswith('pcstk'):
        return int(fields[names.index('r1')], 16)
    return int(fields[-1], 16)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('dxe')
    ap.add_argument('fixture')
    for flag in ('--work', '--easm', '--elfdump', '--census-run'):
        ap.add_argument(flag, required=True)
    ap.add_argument('--only', help='run only the cases whose label contains this')
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    names = cd.layout()
    syms = {row.split()[1]: int(row.split()[2], 16) for row in open(a.fixture) if row.startswith('sym ')}
    cases = [c for c in forms() if a.only is None or a.only in c[0]]
    code = assemble([c[1] for c in cases], a.work, a.easm, a.elfdump)
    long = [c[0] for c, parcels in zip(cases, code) if len(parcels) != 40]
    assert not long, 'longer than the slot: %s' % long
    rnd = random.Random(7)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    state = cd.make_state(rnd, syms['_scr'], 0)
    state[names.index('mode1')] = 0
    lines = ['plus', 'scr ' + ' '.join('%08X' % w for w in scr),
             'watch %x 1' % DATA]
    for (_, _, r2), parcels in zip(cases, code):
        state[names.index('r2')] = r2
        lines.append('%s %s | %x 00000000' % (parcels, ' '.join('%08X' % w for w in state), DATA))
    path = os.path.join(a.work, 'mode.txt')
    open(path, 'w').write('\n'.join(lines) + '\n')
    model = subprocess.check_output([os.path.abspath(a.census_run), a.fixture, path],
                                    universal_newlines=True).split('\n')
    out = path + '.sim'
    if os.path.exists(out):
        os.remove(out)
    batch = [sys.executable, os.path.join(HERE, 'sim_batch.py'), a.dxe, path, '--output', out]
    subprocess.check_call(batch + ['--target', '21571', '--case-timeout', '120'])
    sim = open(out).read().split('\n')
    differ = 0
    for (label, _, _), s, m in zip(cases, sim, model):
        if s.startswith('HALT') or m.startswith(('HALT', 'FAULT')):
            print('%-26s sim %s model %s' % (label, s[:40], m[:40]))
            differ += 1
            continue
        got, want = result(label, s, names), result(label, m, names)
        differ += got != want
        print('%-26s sim %08X model %08X%s' % (label, got, want, '' if got == want else '  DIFFERS'))
    print(len(cases), 'cases,', differ, 'differ')


if __name__ == '__main__':
    main()
