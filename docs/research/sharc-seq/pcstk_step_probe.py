"""`PCSTK` at an interrupt entry, at a loop top, and `RTS`/`RTI` through an entry with high bits (bean ns4-jyvo).

usage: python pcstk_step_probe.py probe.dxe --work DIR --easm PATH --elfdump PATH [--target 21571|21573] [--group NAME]

The cases are single-stepped (groups: `stack`, `loop-*`, `interrupt`) and the debugger reads `PC`, `PCSTK`, `PCSTKP`, `R1` and `CURLCNTR` after every
instruction, so nothing is written to the vector table. Each group of `GROUPS` gets its own
simulator session, because a case can leave the core in a state the next one hangs in. The 21571
needs about 4 minutes of start-up per session. The ADSP-21573 functional simulator starts in about
30 s but fetches with bits 24 and 25 of the return address, which the 21571 ignores: use it to
debug a case, not as the result. A session that prints nothing for minutes is hung: stop it and its
`sharcxi-cas-server.dll` child.
"""
import argparse
import os
import random
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', 'tools'))
import sim_batch as sb  # noqa: E402
import sim_run  # noqa: E402

SFT0I_VECTOR = 0x90000 + 4 * 28   # 48-bit address
RTS = 'push pcstk; pcstk=r2; rts;'
# both body instructions are 48-bit inside a loop, so the last one is 6 parcels after the `DO`
LOOP = 'lcntr=2, do lend until lce; %s; lend: nop;'
LOOP_OFFSET = ('0C0002800000', '0C0002800006')   # the assembler leaves the offset to the linker
INTERRUPT = 'bit set imask 0x10000000; bit set mode1 0x1000; bit set irptl 0x10000000; nop;'
HIGH = (0, 1 << 24, 1 << 25, 1 << 31, 0xFF000000)
# (label, instructions, parcel offset in the slot that R2 points at, high bits of R2, steps)
GROUPS = {'stack': [('RTS', RTS, 8, high, 6) for high in HIGH]
                   + [('RTI', RTS.replace('rts', 'rti'), 8, high, 6) for high in (0, 0xFF000000)],
          'loop-read': [('LOOP', LOOP % 'r1=pcstk', None, 0, 24)],
          'loop-00': [('LOOP', LOOP % 'pcstk=r2', 3, 0, 24)],
          'loop-01': [('LOOP', LOOP % 'pcstk=r2', 3, 1 << 24, 24)],
          'loop-ff': [('LOOP', LOOP % 'pcstk=r2', 3, 0xFF000000, 24)],
          'loop-80': [('LOOP', LOOP % 'pcstk=r2', 3, 1 << 31, 24)],
          'interrupt': [('SFT0I', INTERRUPT, None, 0, 8)],
          # one high bit at a time: which of them keep the loop from ending
          **{'loop-bit%d' % b: [('LOOP', LOOP % 'pcstk=r2', 3, 1 << b, 24)] for b in range(25, 31)}}


def write_cases(a, path, chosen):
    """The case file: one case per `CASES` entry, in order."""
    import census_diff as cd  # needs a current Python, unlike the stepping half
    import mode_pcstk_probe as mp
    names = cd.layout()
    slot = sim_run.elf_symbols(os.path.abspath(a.dxe))['_slot']
    code = mp.assemble([c[1] for c in chosen], a.work, a.easm, a.elfdump)
    code = [c.replace(*LOOP_OFFSET) for c in code]
    rnd = random.Random(7)
    scr = [rnd.getrandbits(32) for _ in range(cd.SCR_WORDS)]
    state = cd.make_state(rnd, sim_run.elf_symbols(os.path.abspath(a.dxe))['_scr'], 0)
    state[names.index('mode1')] = 0
    lines = ['scr ' + ' '.join('%08X' % w for w in scr)]
    for (_, _, offset, high, _), parcels in zip(chosen, code):
        assert len(parcels) == 40, 'longer than the slot: %s' % parcels
        state[names.index('r2')] = 0 if offset is None else (slot + offset) | high
        lines.append('%s %s' % (parcels, ' '.join('%08X' % w for w in state)))
    with open(path, 'w') as f:
        f.write('\n'.join(lines) + '\n')


def step(dxe, casefile, target, meta):
    """Runs under 32-bit Python 3.6: steps every case and prints the registers."""
    home = sim_run.cces_home()
    sys.path.insert(0, sim_run.unpack_wheel())
    os.environ['PATH'] = os.path.join(home, 'System') + os.pathsep + os.environ['PATH']
    os.environ.setdefault('CCES_HOME', home)
    import TpsdkServer.TpsdkServer as T
    syms = sim_run.elf_symbols(dxe)
    scr, _, cases = sb.read_cases(casefile)
    T.Connect(*(sim_run.TARGET_PLUS if target == '21571' else sim_run.TARGET_21573))
    try:
        T.LoadProgram(0, dxe, False)
        T.RemoveAllBreakpoints(0)
        T.SetBreakpointAtAddress(0, syms['_probe_exit'])
        T.Run(0, True)
        info = T.GetRegisterInfoByName(0, ['PC', 'PCSTK', 'PCSTKP', 'R1', 'CURLCNTR'])

        def read(i):
            buf = bytearray((i.BitSize + 7) // 8)
            T.GetRegister(0, i.RegId, buf)
            return int(''.join('%02X' % b for b in buf), 16)

        def show(label):
            print('%-8s PC=%06X PCSTK=%08X PCSTKP=%X R1=%010X CURLCNTR=%X' % ((label,) + tuple(read(i) for i in info)))
            sys.stdout.flush()

        T.SetBreakpointAtAddress(0, syms['_slot'])
        for k, (parcels, state, _) in enumerate(cases):
            ps = [int(parcels[i:i + 4], 16) for i in range(0, len(parcels), 4)]
            T.SetMemory(0, 5, syms['_st'], len(state), 1, bytearray(sb.words_bytes(state)))
            T.SetMemory(0, 5, syms['_scr'], sb.SCR_WORDS, 1, bytearray(sb.words_bytes(scr)))
            T.SetMemory(0, 17, syms['_slot'], len(ps), 1, bytearray(struct.pack('>%dH' % len(ps), *ps)))
            T.Run(0, True)
            if read(info[0]) != syms['_slot']:
                T.Run(0, True)
            label, _, offset, high, steps = meta[k]
            r2 = 0 if offset is None else (syms['_slot'] + offset) | high
            print('case: %s slot=%06X r2=%08X' % (label, syms['_slot'], r2))
            for n in range(steps):
                T.StepAsm(0, True)
                show('step %d' % n)
                if label == 'SFT0I' and read(info[0]) == SFT0I_VECTOR:
                    break
    finally:
        T.Disconnect()


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('dxe')
    for flag in ('--work', '--easm', '--elfdump'):
        ap.add_argument(flag)
    ap.add_argument('--target', choices=['21489', '21571', '21573'], default='21571')
    ap.add_argument('--group', choices=sorted(GROUPS), help='run only this group')
    ap.add_argument('--step', help='(internal) case file to step under 32-bit Python')
    a = ap.parse_args()
    dxe = os.path.abspath(a.dxe)
    if a.step:
        step(dxe, a.step, a.target, GROUPS[a.group])
        return
    if not (a.work and a.easm and a.elfdump):
        ap.error('--work, --easm and --elfdump are required')
    os.makedirs(a.work, exist_ok=True)
    py = sim_run.find_python()
    if not py:
        sys.exit('need 32-bit Python 3.6 (see sim_run.py)')
    for name in [a.group] if a.group else GROUPS:
        path = os.path.join(os.path.abspath(a.work), name + '.txt')
        write_cases(a, path, GROUPS[name])
        print('== %s' % name)
        sys.stdout.flush()
        subprocess.check_call([py, '-u', os.path.abspath(__file__), dxe, '--target', a.target,
                               '--group', name, '--step', path])


if __name__ == '__main__':
    main()
